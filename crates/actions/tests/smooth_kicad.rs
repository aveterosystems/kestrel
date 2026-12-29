//! What KiCad's own program makes of real boards once their tracks are smoothed. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test smooth_kicad -- --ignored --nocapture`. `SMOOTH_BOARD` picks those with
//! this in their path.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::path::PathBuf;
use std::time::Instant;

use ecad_actions::{Draft, Start, Watch, find};
use ecad_edit::History;
use ecad_model::Board;
use kicad_trial::{Trial, faults, new_faults};
use serde_json::json;

/// Boards by people, of two to eight copper layers. KiCad can't judge two others: it counts 164 to 166 shorts on the
/// same file of issue22475, and stops at 499 clearance faults on issue832.
const BOARDS: [&str; 25] = [
    "demos/complex_hierarchy/complex_hierarchy",
    "demos/pic_programmer/pic_programmer",
    "demos/interf_u/interf_u",
    "demos/multichannel/multichannel_mixer",
    "demos/royalblue54L_feather/RoyalBlue54L-Feather",
    "demos/stickhub/StickHub",
    "demos/openair-max/One-Air-Max",
    "demos/cm5_minima/CM5_MINIMA_3",
    "demos/tiny_tapeout/tinytapeout-demo",
    "demos/kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213",
    "demos/video/video",
    "demos/sonde xilinx/sonde xilinx",
    "demos/jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    "demos/vme-wren/vme-wren",
    "qa/data/pcbnew/issue3812",
    "qa/data/pcbnew/issue5093",
    "qa/data/pcbnew/issue5102",
    "qa/data/pcbnew/issue6039",
    "qa/data/pcbnew/issue6284",
    "qa/data/pcbnew/issue7004",
    "qa/data/pcbnew/issue7325",
    "qa/data/pcbnew/issue11814",
    "qa/data/pcbnew/issue14559",
    "qa/data/pcbnew/issue22536",
    "qa/data/pcbnew/issue21482/issue21482",
];

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_finds_nothing_new_and_a_second_time_does_nothing() {
    let only = std::env::var("SMOOTH_BOARD").unwrap_or_default();
    for name in BOARDS.iter().filter(|name| name.contains(&only)) {
        let path = boards::corpus().join("kicad").join(name).with_extension("kicad_pcb");
        let trial = Trial::read(&path);
        let started = Instant::now();
        let (after, said) = match smoothed(&trial, &trial.loaded.board) {
            Ok(done) => done,
            Err(why) => {
                println!("{name}: {why}");
                continue;
            }
        };
        println!("{name}: {said} {:.1} s", started.elapsed().as_secs_f64());
        let was: PathBuf = trial.save(&trial.loaded.board, "before");
        let more = new_faults(&faults(&was), &faults(&trial.save(&after, "after")));
        assert!(more.is_empty(), "{name}: {more:?}");
        assert_eq!(
            smoothed(&trial, &after).err().as_deref(),
            Some("These tracks are smooth already."),
            "{name}"
        );
    }
}

fn smoothed(trial: &Trial, board: &Board) -> Result<(Board, String), String> {
    let start = Start {
        board: trial.filled(board),
        settings: trial.settings.clone(),
        ..Start::default()
    };
    let mut draft = Draft::new(start)?;
    let kind = find("smooth_tracks").unwrap();
    let done = draft.take(kind, &json!({}), Watch::default())?;
    let mut history = History::new(board.clone());
    for command in draft.commands() {
        history.apply(&command).unwrap();
    }
    Ok((history.board().clone(), done.said))
}
