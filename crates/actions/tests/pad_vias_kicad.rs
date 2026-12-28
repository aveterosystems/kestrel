//! What KiCad's own program makes of real boards once their pads have vias of their own, and how many of those boards
//! had none in the pads under their chips. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test pad_vias_kicad -- --ignored --nocapture`.
//! `PAD_VIAS_ON` names other boards, divided by commas.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::path::PathBuf;

use ecad_actions::{Draft, Start, Watch, find};
use ecad_check::drc::{Kind, Progress};
use ecad_edit::History;
use ecad_model::Board;
use ecad_rules::Rules;
use kicad_trial::{Trial, faults, new_faults};
use serde_json::json;

const BOARDS: [&str; 9] = [
    "demos/stickhub/StickHub.kicad_pcb",
    "demos/kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213.kicad_pcb",
    "demos/video/video.kicad_pcb",
    "demos/multichannel/multichannel_mixer.kicad_pcb",
    "demos/tiny_tapeout/tinytapeout-demo.kicad_pcb",
    "demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
    "demos/openair-max/One-Air-Max.kicad_pcb",
    "demos/cm5_minima/CM5_MINIMA_3.kicad_pcb",
    "qa/data/pcbnew/issue5102.kicad_pcb",
];

fn paths() -> Vec<PathBuf> {
    match std::env::var("PAD_VIAS_ON") {
        Ok(names) => names.split(',').map(PathBuf::from).collect(),
        Err(_) => BOARDS
            .iter()
            .map(|path| boards::corpus().join("kicad").join(path))
            .collect(),
    }
}

/// How many pads under chips have an area to give their heat to and no via.
fn without(trial: &Trial, board: &Board) -> usize {
    let rules = Rules::new(board, &trial.settings, boards::draw);
    ecad_check::drc::find(&rules, Kind::NoThermalVias, &Progress::default())
        .unwrap()
        .len()
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_finds_nothing_new_with_a_via_at_each_pad() {
    for path in paths() {
        if !path.exists() {
            println!("{} isn't there", path.display());
            continue;
        }
        let trial = Trial::read(&path);
        let start = Start {
            board: trial.filled(&trial.loaded.board),
            settings: trial.settings.clone(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        let began = std::time::Instant::now();
        let done = draft
            .take(find("add_pad_vias").unwrap(), &json!({}), Watch::default())
            .unwrap();
        let took = began.elapsed().as_secs_f64();
        let mut history = History::new(trial.loaded.board.clone());
        for command in draft.commands() {
            history.apply(&command).unwrap();
        }
        let filled = [&trial.loaded.board, history.board()].map(|board| trial.filled(board));
        let bare = [&filled[0], &filled[1]].map(|board| without(&trial, board));
        println!(
            "{}: {took:.1} s, pads under chips with no via {bare:?}. {}",
            trial.path.display(),
            done.said
        );
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let after = faults(&trial.save(history.board(), "after"));
        let more = new_faults(&before, &after);
        println!(
            "    KiCad finds these less often, read backwards: {:?}",
            new_faults(&after, &before)
        );
        assert!(more.is_empty(), "{}: {more:?}", path.display());
    }
}
