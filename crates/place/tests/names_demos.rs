//! Names of parts on real boards: how many silkscreen findings our own checks and KiCad have before and after they are
//! placed, and how long it takes.
//!
//! `cargo test --release -p ecad-place --test names_demos -- --ignored --nocapture`. `ONLY=video,pic` looks at boards
//! with one of these words in their name, and `BOARD=<file>` at one of your own, which stays as it is. The boards go
//! to `~/.cache/ecad-placement/out`, or to `PLACE_OUT`.

mod bench;

use std::io::Write;
use std::time::Instant;

use bench::demos::{BOARDS, Demo, faults_of};
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_edit::{Command, name_of_part};
use ecad_model::*;
use ecad_place::{Captions, Names, place_names};
use ecad_rules::ItemId;

const LARGE: [&str; 3] = [
    "royalblue54L_feather/RoyalBlue54L-Feather",
    "vme-wren/vme-wren",
    "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
];
/// As our checks and KiCad's report call them. The last two are about the size of letters.
const KINDS: [(Kind, &str); 5] = [
    (Kind::SilkOverMask, "silk_over_copper"),
    (Kind::SilkOverlap, "silk_overlap"),
    (Kind::SilkEdge, "silk_edge_clearance"),
    (Kind::TextHeight, "text_height"),
    (Kind::TextThickness, "text_thickness"),
];

/// How many findings there are about silkscreen and letters: all, and those about names of parts.
fn findings(demo: &Demo, board: &Board) -> (usize, usize) {
    let checked = Checked::new(demo.rules(board), &Progress::default()).expect("not stopped");
    let is_name = |id: &ItemId| match id {
        ItemId::PropertyText(part, property) => {
            name_of_part(board, *part) == Some(ecad_edit::Item::Property(*part, *property))
        }
        _ => false,
    };
    let is_silk = |finding: &Finding| KINDS.iter().any(|(kind, _)| *kind == finding.kind);
    let all: Vec<Finding> = checked.findings().into_iter().filter(is_silk).collect();
    let of_names = all.iter().filter(|finding| finding.items.iter().any(is_name));
    (all.len(), of_names.count())
}

#[test]
#[ignore = "needs the KiCad corpus and KiCad"]
fn names_on_real_boards_have_fewer_findings() {
    println!(
        "board | names, moved, smaller, hidden, unclear | engine | ours, all | ours, names | s | KiCad, silkscreen"
    );
    let own = std::env::var_os("BOARD");
    let boards: Vec<Demo> = match own {
        Some(file) => vec![Demo::read(file.into())],
        None => {
            let only = std::env::var("ONLY").unwrap_or_default();
            let all = BOARDS.into_iter().chain(LARGE);
            let wanted = all.filter(|name| only.split(',').any(|word| name.contains(word)));
            wanted.map(Demo::load).collect()
        }
    };
    let mut worse = Vec::new();
    for demo in boards {
        let board = demo.loaded.board.clone();
        let rules = demo.rules(&board);
        let started = Instant::now();
        let names = place_names(&rules, None, Captions::default(), &|| true).expect("not stopped");
        let seconds = started.elapsed().as_secs_f64();
        let after = Command::PlaceNames(names.places.clone())
            .on(&board)
            .expect("a board")
            .board;
        let after = Command::HideNames(names.hidden.clone())
            .on(&after)
            .expect("a board")
            .board;
        let (ours, ours_after) = (findings(&demo, &board), findings(&demo, &after));
        print!(
            "{} | {} {} {} {} {} | {:?} | {} {} | {} {} | {seconds:.2} | ",
            demo.name,
            names.looked_at,
            names.places.len(),
            smaller(&names),
            names.hidden.len(),
            names.unclear.len(),
            names.findings,
            ours.0,
            ours_after.0,
            ours.1,
            ours_after.1,
        );
        // KiCad takes far longer on the largest board, and somebody may not wait for it.
        std::io::stdout().flush().expect("an output");
        let kicad = |board: &Board, what: &str| -> usize {
            let kinds = KINDS.map(|(_, name)| name);
            faults_of(&demo.save(board, what), &kinds)
                .iter()
                .map(|(_, count)| count)
                .sum()
        };
        let (theirs, theirs_after) = (kicad(&board, "names-before"), kicad(&after, "names-after"));
        println!("{theirs} {theirs_after}");
        if ours_after > ours || theirs_after > theirs {
            worse.push(demo.name.clone());
        }
    }
    assert!(worse.is_empty(), "{worse:?}");
}

fn smaller(names: &Names) -> usize {
    names.places.iter().filter(|place| place.letters.is_some()).count()
}
