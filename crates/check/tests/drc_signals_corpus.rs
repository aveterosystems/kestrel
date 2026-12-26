//! Return paths and crosstalk on KiCad's demo boards with planes, every net class checked. Nothing to compare with, so
//! this says how many there are and shows some to look at by eye.
//!
//! `cargo test --release -p ecad-check --test drc_signals_corpus -- --ignored --nocapture`

mod boards;

use std::sync::Arc;
use std::time::Instant;

use ecad_check::drc::{Checked, Kind, Progress};
use ecad_model::SignalChecks;
use ecad_rules::Rules;

const BOARDS: [&str; 5] = [
    "cm5_minima/CM5_MINIMA_3",
    "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    "vme-wren/vme-wren",
    "video/video",
    "stickhub/StickHub",
];

#[test]
#[ignore]
fn findings_on_demo_boards() {
    for name in BOARDS {
        let path = boards::corpus().join(format!("refilled-10.0.0/demos/{name}.kicad_pcb"));
        let Ok(loaded) = ecad_kicad::load_board(&path) else {
            println!("{name}: not in the corpus");
            continue;
        };
        let settings = ecad_kicad::load_settings(&path, &loaded).unwrap();
        let mut board = loaded.board;
        let mut classes: Vec<Arc<str>> = board.classes.iter().map(|c| c.name.clone()).collect();
        classes.push("Default".into());
        board.signal_checks = Arc::new(SignalChecks {
            gaps: true,
            changes: true,
            crosstalk: true,
            classes,
            ..Default::default()
        });
        let started = Instant::now();
        let checked = Checked::new(Rules::new(&board, &settings, boards::draw), &Progress::default()).unwrap();
        let took = started.elapsed();
        let findings = checked.findings();
        let count = |kind| findings.iter().filter(|f| f.kind == kind).count();
        println!(
            "{name}: {} tracks, gaps {}, changes {}, crosstalk {}, whole check {took:.1?}",
            board.tracks.len(),
            count(Kind::ReferenceGap),
            count(Kind::ReferenceChange),
            count(Kind::Crosstalk)
        );
        for kind in [Kind::ReferenceGap, Kind::ReferenceChange, Kind::Crosstalk] {
            let some = findings.iter().filter(|f| f.kind == kind).take(4);
            for f in some {
                let (x, y) = (f.at.x as f64 / 1e6, f.at.y as f64 / 1e6);
                println!(
                    "  ({x:.2}, {y:.2}) found {:?} wanted {:?}: {}",
                    f.found,
                    f.wanted,
                    f.note.as_deref().unwrap_or("")
                );
            }
        }
    }
}
