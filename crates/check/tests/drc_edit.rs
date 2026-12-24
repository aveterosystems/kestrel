//! Checks KiCad's own boards again after edits, which has to give what a check of the whole board
//! gives, and shows how long both take.
//!
//! Run it with `cargo test --release -p ecad-check --test drc_edit -- --ignored --nocapture`.
//! `DRC_BOARD=vme-wren` looks at boards with that in their path alone. `DRC_ALL=1` switches on what the projects ignore,
//! and compares with libraries too.

mod boards;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use boards::{corpus, draw};
use ecad_check::drc::{Checked, Kind, Progress};
use ecad_kicad::{FootprintFiles, KicadFolders};
use ecad_model::{Board, DesignSettings, Footprint, Point, Severity, Track, TrackShape};
use ecad_rules::Rules;

/// Numbers that are the same on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit.max(1)
    }

    /// Up to a millimetre each way.
    fn step(&mut self) -> Point {
        let mut one = || self.below(2_000_001) as i64 - 1_000_000;
        Point::new(one(), one())
    }
}

fn moved(track: &Track, by: Point) -> Track {
    let mut track = *track;
    match &mut track.shape {
        TrackShape::Line { start, end } => (*start, *end) = (*start + by, *end + by),
        TrackShape::Arc(arc) => (arc.start, arc.mid, arc.end) = (arc.start + by, arc.mid + by, arc.end + by),
    }
    track
}

const EDITS: [&str; 8] = [
    "move a track",
    "move a footprint",
    "delete a via",
    "copy a track",
    "delete a track",
    "move a via",
    "nudge a fill",
    "delete a zone",
];

fn edit(board: &mut Board, what: usize, dice: &mut Dice) {
    let (tracks, vias) = (board.tracks.len(), board.vias.len());
    let (footprints, zones) = (board.footprints.len(), board.zones.len());
    let n = dice.below([tracks, footprints, vias, tracks, tracks, vias, zones, zones][what]);
    let by = dice.step();
    match what {
        0 if tracks > 0 => Arc::make_mut(&mut board.tracks)[n] = moved(&board.tracks[n], by),
        1 if footprints > 0 => {
            let footprint: &mut Arc<Footprint> = &mut Arc::make_mut(&mut board.footprints)[n];
            let place = &mut Arc::make_mut(footprint).place;
            place.at = place.at + by;
        }
        2 if vias > 0 => drop(Arc::make_mut(&mut board.vias).remove(n)),
        3 if tracks > 0 => {
            let copy = moved(&board.tracks[n], by);
            Arc::make_mut(&mut board.tracks).insert(n / 2, copy);
        }
        4 if tracks > 0 => drop(Arc::make_mut(&mut board.tracks).remove(n)),
        5 if vias > 0 => {
            let via = &mut Arc::make_mut(&mut board.vias)[n];
            via.at = via.at + by;
        }
        6 if zones > 0 => {
            let zone = Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[n]);
            if let Some(corner) = zone.fills.first_mut().and_then(|fill| fill.outline.last_mut()) {
                *corner = *corner + by;
            }
        }
        7 if zones > 0 => drop(Arc::make_mut(&mut board.zones).remove(n)),
        _ => {}
    }
}

fn switch_on(settings: &mut DesignSettings, board: &Board, path: &Path) {
    settings.severities.retain(|_, severity| *severity != Severity::Ignore);
    let error = |kind: &Kind| (kind.key().into(), Severity::Error);
    let ignored = Kind::ALL
        .iter()
        .filter(|kind| kind.usual_severity() == Severity::Ignore);
    settings.severities.extend(ignored.map(error));
    let shared = PathBuf::from("/Applications/KiCad/KiCad.app/Contents/SharedSupport");
    let folders = KicadFolders {
        settings: shared.join("template"),
        shared,
    };
    let wanted = board.footprints.iter().map(|f| &f.library);
    let found = FootprintFiles::default().find(path, &board.layers, wanted, &folders, &|| false);
    settings.library_footprints = found.map(Arc::new);
}

fn told(checked: &Checked) -> Vec<String> {
    let mut told: Vec<String> = checked.findings().iter().map(|f| format!("{f:?}")).collect();
    told.sort();
    told
}

#[test]
#[ignore = "needs the KiCad corpus"]
fn after_an_edit_all_is_as_in_a_full_check() {
    let corpus = corpus();
    let only = std::env::var("DRC_BOARD").ok();
    let is_all = std::env::var_os("DRC_ALL").is_some();
    let files = std::fs::read_dir(corpus.join("drc-10.0.0")).expect("the reports of kicad-cli");
    let mut names: Vec<String> = files
        .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(".json")?.replace('+', "/")))
        .filter(|name| only.as_ref().is_none_or(|only| name.contains(only.as_str())))
        .collect();
    names.sort();
    let mut wrong = 0;
    for name in names {
        let path = corpus.join("kicad").join(&name);
        let Ok(loaded) = ecad_kicad::load_board(&path) else {
            continue;
        };
        let mut settings = ecad_kicad::load_settings(&path, &loaded).expect("settings");
        if is_all {
            switch_on(&mut settings, &loaded.board, &path);
        }
        let start = Instant::now();
        let mut board = loaded.board.clone();
        let mut checked = Checked::new(Rules::new(&board, &settings, draw), &Progress::default()).expect("not stopped");
        let full = start.elapsed();
        let mut dice = Dice(name.len() as u64);
        let mut slowest = (Duration::ZERO, "");
        for (n, what) in EDITS.iter().enumerate() {
            edit(&mut board, n, &mut dice);
            let start = Instant::now();
            assert!(checked.update(&board, &Progress::default()));
            let time = start.elapsed();
            if only.is_some() {
                println!("{name}: {what}: {time:.1?}");
            }
            slowest = slowest.max((time, what));
            let whole = Checked::new(Rules::new(&board, &settings, draw), &Progress::default()).expect("not stopped");
            let (ours, theirs) = (told(&checked), told(&whole));
            if ours != theirs {
                wrong += 1;
                println!("{name}: {what}: {} findings and not {}", ours.len(), theirs.len());
                let only = |a: &[String], b: &[String]| {
                    a.iter().filter(|f| !b.contains(f)).take(3).cloned().collect::<Vec<_>>()
                };
                println!("  only after the edit: {:#?}", only(&ours, &theirs));
                println!("  only in full: {:#?}", only(&theirs, &ours));
                checked = whole;
            }
        }
        if full.as_millis() > 100 {
            println!("{name}: {full:.1?} in full, {:.1?} to {}", slowest.0, slowest.1);
        }
    }
    assert_eq!(wrong, 0, "edits after which something is missed or left");
}
