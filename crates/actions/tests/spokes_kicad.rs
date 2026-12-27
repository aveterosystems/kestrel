//! What KiCad's own program makes of real boards once their missing thermal spokes are added. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test spokes_kicad -- --ignored --nocapture`.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use ecad_actions::{Draft, Start, find};
use ecad_edit::History;
use ecad_route::Watch;
use kicad_trial::{Trial, faults, new_faults};
use serde_json::json;

/// Boards with pads that too few spokes join, and how many of those KiCad may still find afterwards: they're walled in.
const BOARDS: [(&str, usize); 6] = [
    ("demos/interf_u/interf_u.kicad_pcb", 0),
    ("qa/data/pcbnew/issue832.kicad_pcb", 1),
    ("qa/data/pcbnew/issue3812.kicad_pcb", 2),
    ("qa/data/pcbnew/issue5093.kicad_pcb", 0),
    ("qa/data/pcbnew/issue6039.kicad_pcb", 2),
    ("qa/data/pcbnew/issue6284.kicad_pcb", 3),
];

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_counts_our_spokes_and_finds_nothing_new() {
    for (path, left) in BOARDS {
        let trial = Trial::read(&boards::corpus().join("kicad").join(path));
        let start = Start {
            board: trial.filled(&trial.loaded.board),
            settings: trial.settings.clone(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        let kind = find("add_thermal_spokes").unwrap();
        let done = draft.take(kind, &json!({}), Watch::default()).unwrap();
        let mut history = History::new(trial.loaded.board.clone());
        for command in draft.commands() {
            history.apply(&command).unwrap();
        }
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let after = faults(&trial.save(history.board(), "after"));
        let starved =
            |found: &std::collections::BTreeMap<String, usize>| found.get("starved_thermal").copied().unwrap_or(0);
        println!("{path}: {} -> {}. {}", starved(&before), starved(&after), done.said);
        let more = new_faults(&before, &after);
        assert!(more.is_empty(), "{path}: {more:?}");
        assert!(starved(&before) > left && starved(&after) <= left, "{path}");
    }
}
