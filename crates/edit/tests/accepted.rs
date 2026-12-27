//! Accepting findings on a board, as far as the project file and what is read from it again.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::{ChecksOf, check_settings_text, load_board, name_exclusions, write_board};
use ecad_model::*;
use ecad_rules::ItemId;

fn violation(items: &[ItemId]) -> Violation {
    Violation {
        kind: "clearance".into(),
        at: Point::mm(110.0, 100.0),
        layer: None,
        items: items.to_vec(),
    }
}

fn accept(items: &[ItemId]) -> Command {
    Command::Accept(vec![violation(items)])
}

fn checks(board: &Board) -> CheckSettings {
    board.check_settings.as_deref().cloned().unwrap_or_default()
}

#[test]
fn a_finding_is_accepted_explained_and_reopened() {
    let mut h = history();
    let two = accept(&[ItemId::Track(0), ItemId::Pad(0, 0)]);
    let done = step(&mut h, two.clone());
    let accepted = checks(&done.board).exclusions;
    assert_eq!(accepted.len(), 1);
    // The same once more changes nothing.
    assert!(step(&mut h, two).change.is_empty());
    let why = Command::Checks(CheckEdit::Explain(accepted[0].clone(), "one net".into()));
    let explained = checks(&step(&mut h, why).board).exclusions;
    assert_eq!(&*explained[0].comment, "one net");
    // Whoever has it from before the reason means the same one.
    let reopened = step(&mut h, Command::Checks(CheckEdit::Reopen(accepted)));
    assert!(checks(&reopened.board).exclusions.is_empty());
}

#[test]
fn a_kind_is_as_bad_as_it_is_set_until_it_is_set_back() {
    let mut h = history();
    let set = |severity| Command::Checks(CheckEdit::Severity("clearance".into(), severity));
    let off = step(&mut h, set(Some(Severity::Ignore)));
    assert_eq!(checks(&off.board).severities["clearance"], Severity::Ignore);
    let usual = step(&mut h, set(None));
    assert!(checks(&usual.board).severities.is_empty());
}

/// Things from the file, copies of them, and a part whose pad the app made without a number.
#[test]
fn what_is_accepted_is_found_again_in_the_saved_file() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let (tracks, parts) = (loaded.board.tracks.len() as u32, loaded.board.footprints.len() as u32);
    let (items, by) = (vec![R1, Item::Track(0)], Point::mm(0.0, 20.0));
    step(&mut h, Command::Duplicate { items, by });
    let point = TestPoint {
        size: mm(1.0),
        hole: None,
    };
    let place = Point::mm(130.0, 120.0);
    let new = New::test_point(h.board(), point, NetId::NONE, Side::Top, place).unwrap();
    step(&mut h, Command::Add(vec![new]));
    let wanted: [&[ItemId]; 5] = [
        &[ItemId::Track(0), ItemId::Pad(0, 0)],
        &[ItemId::Track(tracks), ItemId::Pad(parts, 1)],
        &[ItemId::Pad(parts + 1, 0)],
        &[ItemId::Zone(0), ItemId::Footprint(1)],
        &[ItemId::FootprintShape(0, 0)],
    ];
    for items in wanted {
        step(&mut h, accept(items));
    }
    let board = h.board();
    let made = write_board(&loaded, board).unwrap();
    let named = name_exclusions(&loaded, board, &made).unwrap().unwrap();
    assert_eq!(named.exclusions.len(), wanted.len());

    let folder = Folder::new("accepted");
    let path = folder.0.join("a.kicad_pcb");
    let project = path.with_extension("kicad_pro");
    std::fs::write(&path, made.to_bytes()).unwrap();
    let text = check_settings_text(
        &project,
        ChecksOf::Board,
        Some("{}".into()),
        &CheckSettings::default(),
        &named,
    );
    std::fs::write(&project, text.unwrap().unwrap()).unwrap();
    let again = load_board(&path).unwrap();
    let read = again.check_settings_in(&project).exclusions;
    assert_eq!(read.len(), wanted.len());
    let before = checks(board).exclusions;
    for exclusion in &read {
        let items = places(&again.board, exclusion);
        assert!(items.iter().all(|place| place != "nowhere"), "{exclusion:?}");
        assert!(
            before.iter().any(|e| places(board, e) == items),
            "{items:?} of {before:?}"
        );
    }
}

/// Where the things of an accepted finding are, as a file may have them in another order.
fn places(board: &Board, exclusion: &Exclusion) -> Vec<String> {
    let place = |item: &Whose| {
        let part = item
            .part
            .and_then(|src| board.footprints.iter().find(|f| f.src == Some(src)));
        if let Some(part) = part {
            let pad = part.pads.iter().position(|p| p.src == item.src);
            let drawn = part.shapes.iter().position(|s| s.src == item.src);
            let is_there = pad.or(drawn).is_some();
            return is_there.then(|| format!("{:?} {pad:?} {drawn:?}", part.place.at));
        }
        let track = board
            .tracks
            .iter()
            .find(|t| t.src == item.src)
            .map(|t| format!("{:?}", t.shape));
        let area = board
            .zones
            .iter()
            .position(|z| z.src == item.src)
            .map(|n| format!("area {n}"));
        let whole = board
            .footprints
            .iter()
            .find(|f| f.src == item.src)
            .map(|f| format!("{:?}", f.place.at));
        track.or(area).or(whole)
    };
    let place = |item| place(item).unwrap_or("nowhere".to_owned());
    exclusion.items.iter().map(place).collect()
}
