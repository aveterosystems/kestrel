//! What KiCad's own program makes of real boards whose copper areas are drawn anew by `add_area`, with narrow spokes to
//! the pads of small parts and with the spokes of the area, before and after `add_thermal_spokes`. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test areas_kicad -- --ignored --nocapture`.
//! `AREAS_ON` names other boards, divided by commas.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::path::PathBuf;
use std::sync::Arc;

use ecad_actions::{Draft, Start, Watch, find};
use ecad_edit::{Command, History, Item};
use ecad_model::{Board, NetId, Nm, PadJoin, Zone};
use kicad_trial::{Trial, faults, new_faults};
use serde_json::{Value, json};

const BOARDS: [&str; 4] = [
    "demos/stickhub/StickHub.kicad_pcb",
    "demos/tiny_tapeout/tinytapeout-demo.kicad_pcb",
    "demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
    "demos/cm5_minima/CM5_MINIMA_3.kicad_pcb",
];

/// The spokes that pads of small parts get.
const NARROW: Nm = 250_000;

fn paths() -> Vec<PathBuf> {
    match std::env::var("AREAS_ON") {
        Ok(names) => names.split(',').map(PathBuf::from).collect(),
        Err(_) => BOARDS
            .iter()
            .map(|path| boards::corpus().join("kicad").join(path))
            .collect(),
    }
}

fn take(draft: &mut Draft, name: &str, given: Value) -> Result<String, String> {
    let done = draft.take(find(name).unwrap(), &given, Watch::default())?;
    Ok(done.said)
}

/// What `add_area` takes for an area like this one. On each layer the first of a net is drawn over the whole board.
fn given(board: &Board, zone: &Zone, over_all: bool) -> Value {
    let layers = zone.layers.iter().map(|layer| &*board.layers[layer.0 as usize].name);
    let mm = |v: i64| v as f64 / 1e6;
    let mut given = json!({ "net": &*board.nets[zone.net.0 as usize].name, "layers": layers.collect::<Vec<_>>() });
    if !over_all {
        given["corners_mm"] = zone.outline[0].iter().map(|p| json!([mm(p.x), mm(p.y)])).collect();
    }
    given
}

/// The board with its areas drawn anew, whole boards first.
fn poured(trial: &Trial) -> History {
    let mut history = History::new(trial.loaded.board.clone());
    let is_copper = |zone: &Zone| zone.keepout.is_none() && !zone.teardrop && zone.net != NetId::NONE;
    let zones = trial.loaded.board.zones.clone();
    let mut old: Vec<(u32, &Arc<Zone>)> = (0..).zip(zones.iter()).filter(|(_, zone)| is_copper(zone)).collect();
    let items = old.iter().map(|(n, _)| Item::Zone(*n)).collect();
    history.apply(&Command::Delete { items }).unwrap();
    let start = Start {
        board: history.board().clone(),
        settings: trial.settings.clone(),
        ..Start::default()
    };
    let mut draft = Draft::new(start).unwrap();
    old.sort_by_key(|(_, zone)| zone.priority);
    for (_, zone) in old {
        let whole = zone.priority == 0;
        let first = whole.then(|| take(&mut draft, "add_area", given(&trial.loaded.board, zone, true)));
        if first.is_none_or(|done| done.is_err()) {
            // One that is no use at our clearance is left out.
            let _ = take(&mut draft, "add_area", given(&trial.loaded.board, zone, false));
        }
    }
    for command in draft.commands() {
        history.apply(&command).unwrap();
    }
    history
}

/// The board once missing thermal spokes are added.
fn mended(trial: &Trial, board: &Board) -> Board {
    let start = Start {
        board: trial.filled(board),
        settings: trial.settings.clone(),
        ..Start::default()
    };
    let mut draft = Draft::new(start).unwrap();
    // It says so when there are none.
    let _ = take(&mut draft, "add_thermal_spokes", json!({}));
    draft.board().clone()
}

/// The board with the spokes of the areas at every pad.
fn with_wide_spokes(narrow: &Board) -> (Board, usize) {
    let (mut wide, mut count) = (narrow.clone(), 0);
    for part in Arc::make_mut(&mut wide.footprints) {
        if part.pads.iter().all(|pad| pad.joining.spoke_width != Some(NARROW)) {
            continue;
        }
        for pad in &mut Arc::make_mut(part).pads {
            count += usize::from(pad.joining.spoke_width == Some(NARROW));
            pad.joining.spoke_width = pad.joining.spoke_width.filter(|width| *width != NARROW);
        }
    }
    (wide, count)
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn narrow_spokes_to_small_parts_leave_nothing_new_for_kicad() {
    for path in paths() {
        let trial = Trial::read(&path);
        let narrow = poured(&trial).board().clone();
        let (wide, count) = with_wide_spokes(&narrow);
        let boards = [("wide", &wide), ("narrow", &narrow)];
        let found = boards.map(|(name, board)| {
            let whole = mended(&trial, board);
            [
                faults(&trial.save(board, name)),
                faults(&trial.save(&whole, &format!("{name}-mended"))),
            ]
        });
        let starved = found.each_ref().map(|both| {
            both.each_ref()
                .map(|found| found.get("starved_thermal").copied().unwrap_or(0))
        });
        let joined = |board: &Board| {
            let pads = board.footprints.iter().flat_map(|part| &part.pads);
            pads.filter(|pad| pad.joining.join == Some(PadJoin::Spokes)).count()
        };
        let no_longer_solid = joined(&narrow) - joined(&trial.loaded.board);
        let mismatch = found[1][0].get("lib_footprint_mismatch");
        println!(
            "{}: {count} pads with narrow spokes, {no_longer_solid} of them solid before. Starved, and once mended: wide {:?}, narrow {:?}. Parts unlike their \
             library: {mismatch:?}",
            path.display(),
            starved[0],
            starved[1]
        );
        let more = new_faults(&found[0][1], &found[1][1]);
        println!(
            "    new with narrow ones: {:?}, mended {more:?}",
            new_faults(&found[0][0], &found[1][0])
        );
        assert!(count > 0 && more.is_empty(), "{}: {more:?}", path.display());
    }
}
