//! Puts faults into KiCad's own boards, one at a time and at random places, and looks whether each is told: by a
//! check after the edit and by a check of the whole board, and no longer once it is taken out again.
//!
//! Run it with `cargo test --release -p ecad-check --test drc_faults -- --ignored --nocapture`.
//! `DRC_BOARD=video` looks at boards with that in their path alone.

mod boards;
mod dice;
mod faults;
mod judge;

use std::collections::BTreeMap;
use std::sync::Arc;

use boards::{corpus, draw};
use dice::Dice;
use ecad_check::drc::{Checked, Finding, Progress};
use ecad_connect::{Connectivity, ItemId};
use ecad_model::{Board, DesignSettings, NetId, Track, TrackShape};
use ecad_rules::Rules;

/// How many faults of each kind go into a board.
const EACH: usize = 6;

fn each_board(mut look: impl FnMut(&str, &Board, &DesignSettings)) {
    let only = std::env::var("DRC_BOARD").ok();
    let files = std::fs::read_dir(corpus().join("drc-10.0.0")).expect("the reports of kicad-cli");
    let mut names: Vec<String> = files
        .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(".json")?.replace('+', "/")))
        .filter(|name| only.as_ref().is_none_or(|only| name.contains(only.as_str())))
        .collect();
    names.sort();
    for name in names {
        let path = corpus().join("kicad").join(&name);
        let Ok(loaded) = ecad_kicad::load_board(&path) else {
            continue;
        };
        let mut settings = ecad_kicad::load_settings(&path, &loaded).expect("settings");
        settings.checks.severities.clear();
        settings.checks.exclusions.clear();
        if !loaded.board.tracks.is_empty() {
            look(&name, &loaded.board, &settings);
        }
    }
}

fn full(board: &Board, settings: &DesignSettings) -> Checked {
    Checked::new(Rules::new(board, settings, draw), &Progress::default()).expect("not stopped")
}

fn in_order(findings: &[Finding]) -> Vec<String> {
    let mut words: Vec<String> = findings.iter().map(|f| format!("{f:?}")).collect();
    words.sort();
    words
}

#[derive(Default)]
struct Count {
    faults: usize,
    found: usize,
    allowed: usize,
    kept_quiet: usize,
}

#[test]
#[ignore = "needs the KiCad corpus"]
fn every_fault_put_in_is_told() {
    let mut counts: BTreeMap<&str, Count> = BTreeMap::new();
    let mut wrong = Vec::new();
    each_board(|name, board, settings| {
        let mut checked = full(board, settings);
        // Whole checks of a bad board take long, and its thousands of findings longer to compare.
        let is_small = checked.findings().len() < 3_000 && board.tracks.len() < 5_000;
        let before = is_small.then(|| in_order(&checked.findings()));
        let count_before = checked.findings().len();
        let mut dice = Dice(name.len() as u64);
        for &(kind, put_in) in faults::ALL {
            let faults = (0..EACH * 10)
                .filter_map(|_| put_in(&checked, board, &mut dice))
                .take(EACH);
            let faults: Vec<_> = faults.collect();
            for fault in faults {
                assert!(checked.update(&fault.board, &Progress::default()));
                let mut is_told = vec![fault.is_told_in(&checked.findings())];
                if is_small {
                    is_told.push(fault.is_told_in(&full(&fault.board, settings).findings()));
                }
                let count = counts.entry(kind).or_default();
                let is_right = is_told.iter().all(|&is_told| is_told == fault.is_wrong);
                match fault.is_wrong {
                    true => (count.faults, count.found) = (count.faults + 1, count.found + usize::from(is_right)),
                    false => {
                        (count.allowed, count.kept_quiet) =
                            (count.allowed + 1, count.kept_quiet + usize::from(is_right));
                    }
                }
                if !is_right {
                    wrong.push(format!("{name}: {kind}: {}, told: {is_told:?}", fault.words));
                }
                assert!(checked.update(board, &Progress::default()));
                let is_as_before = match &before {
                    Some(before) => *before == in_order(&checked.findings()),
                    None => checked.findings().len() == count_before,
                };
                if !is_as_before {
                    wrong.push(format!("{name}: {kind}: {}: not as before once taken out", fault.words));
                }
            }
        }
    });
    println!(
        "{:30}{:>8}{:>8}{:>10}{:>12}",
        "fault", "put in", "found", "allowed", "kept quiet"
    );
    for (
        kind,
        Count {
            faults,
            found,
            allowed,
            kept_quiet,
        },
    ) in &counts
    {
        println!("{kind:30}{faults:>8}{found:>8}{allowed:>10}{kept_quiet:>12}");
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Moves one end of a track away, by up to a millimetre.
fn pull_end(track: &Track, dice: &mut Dice) -> Track {
    let most = [1_000, 100_000, 1_000_000][dice.below(3)];
    let by = dice.step(most);
    let mut track = *track;
    match &mut track.shape {
        TrackShape::Line { end, .. } => *end = *end + by,
        TrackShape::Arc(arc) => arc.end = arc.end + by,
    }
    track
}

/// Whether the net is in as many pieces as the judge says, and has the lines that it takes to join them. `None` if
/// the judge cannot tell.
fn has_right_pieces(board: &Board, connected: &Connectivity, net: NetId) -> Option<(usize, bool)> {
    let ours = judge::opens::pieces_of(board, connected, net)?;
    let theirs: Vec<Vec<ItemId>> = connected.clusters(net).collect();
    // An island of a zone alone needs no line, as in KiCad. It is told as copper that is joined to nothing.
    let is_island = |piece: &&Vec<ItemId>| piece.iter().all(|id| matches!(id, ItemId::Fill { .. }));
    let islands = theirs.iter().filter(is_island).count();
    let lines = (theirs.len() - islands).saturating_sub(1);
    Some((ours, theirs.len() == ours && connected.missing_on(net) == lines))
}

#[test]
#[ignore = "needs the KiCad corpus"]
fn every_net_that_comes_apart_is_open() {
    let (mut cuts, mut opened, mut in_doubt) = (0, 0, 0);
    let mut wrong = Vec::new();
    each_board(|name, board, _| {
        let mut connected = Connectivity::new(board);
        let missing_before = connected.missing();
        let mut dice = Dice(name.len() as u64);
        for _ in 0..EACH * 2 {
            let n = dice.below(board.tracks.len());
            let track = board.tracks[n];
            if track.net == NetId::NONE {
                continue;
            }
            let mut changed = board.clone();
            let tracks = Arc::make_mut(&mut changed.tracks);
            match dice.below(2) {
                0 => drop(tracks.remove(n)),
                _ => tracks[n] = pull_end(&track, &mut dice),
            }
            let before = has_right_pieces(board, &connected, track.net);
            connected.update(&changed);
            let after = has_right_pieces(&changed, &connected, track.net);
            let is_same_whole = Connectivity::new(&changed).missing() == connected.missing();
            connected.update(board);
            if !is_same_whole || connected.missing() != missing_before {
                wrong.push(format!("{name}: track {n}: an update differs from a new look"));
            }
            let (Some((before, _)), Some((after, is_right))) = (before, after) else {
                in_doubt += 1;
                continue;
            };
            cuts += 1;
            opened += usize::from(after > before);
            if !is_right {
                wrong.push(format!(
                    "{name}: track {n}: not in {after} pieces, or not with lines for them"
                ));
            }
        }
    });
    println!("{cuts} tracks cut or pulled, {opened} nets came apart by it, {in_doubt} in doubt");
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
