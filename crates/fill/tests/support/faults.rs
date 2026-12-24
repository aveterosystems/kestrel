//! Our copper written into a board, and what KiCad's own checks say about it.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_fill::Filled;
use ecad_kicad::{Tree, length, load_board, quote};
use ecad_model::{Board, Zone, ZoneFill};
use ecad_rules::ItemId;

use super::kicad;

/// How often each kind of fault names an area.
pub type Faults = BTreeMap<String, usize>;

/// A copy of the board and its project with our copper in place of KiCad's.
pub fn with_our_copper(path: &Path, filled: &Filled) -> PathBuf {
    let mut loaded = load_board(path).unwrap();
    let board = loaded.board.clone();
    for (n, zone) in board.zones.iter().enumerate() {
        put(&mut loaded.tree, &board, zone, &filled.fills(ItemId::Zone(n as u32)));
    }
    for (f, footprint) in board.footprints.iter().enumerate() {
        for (n, zone) in footprint.zones.iter().enumerate() {
            let id = ItemId::FootprintZone(f as u32, n as u32);
            put(&mut loaded.tree, &board, zone, &filled.fills(id));
        }
    }
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fill-faults");
    std::fs::create_dir_all(&folder).unwrap();
    let copy = folder.join(path.file_name().unwrap());
    std::fs::write(&copy, loaded.tree.to_bytes()).unwrap();
    for settings in ["kicad_pro", "kicad_dru"] {
        // Not every board has them.
        let _ = std::fs::copy(path.with_extension(settings), copy.with_extension(settings));
    }
    copy
}

fn put(tree: &mut Tree, board: &Board, zone: &Zone, fills: &[ZoneFill]) {
    let Some(id) = zone.src.filter(|_| zone.keepout.is_none()) else {
        return;
    };
    let old: Vec<u32> = tree.node(id).unwrap().all("filled_polygon").map(|n| n.id()).collect();
    for node in old {
        tree.remove(node).unwrap();
    }
    for fill in fills {
        let name = quote(&board.layers[fill.layer.0 as usize].name);
        let mut text = format!("(filled_polygon (layer {name})");
        if fill.island {
            text += " (island yes)";
        }
        text += " (pts";
        for p in &fill.outline {
            write!(text, " (xy {} {})", length(p.x), length(p.y)).unwrap();
        }
        text += "))";
        tree.insert(id, None, &text).unwrap();
    }
}

/// Lets KiCad check a board as it is, without filling anything. `None` when KiCad cannot read it.
pub fn check(board: &Path) -> Option<Faults> {
    let report = board.with_extension("drc.json");
    let args = ["pcb", "drc", "--format", "json", "-o"];
    let run = Command::new(kicad())
        .args(args)
        .arg(&report)
        .arg(board)
        .output()
        .unwrap();
    run.status.success().then(|| faults(&report))
}

/// The faults in a report that name an area, and every narrow connection: KiCad names any copper near those.
pub fn faults(report: &Path) -> Faults {
    let text = std::fs::read_to_string(report).unwrap_or_default();
    let mut found = Faults::new();
    // The items of a fault stand before its type.
    let mut before = "";
    for part in text.split("\"type\": \"") {
        let kind = part.split('"').next().unwrap();
        if kind == "connection_width" || before.contains("\"description\": \"Zone") {
            *found.entry(kind.into()).or_default() += 1;
        }
        before = part;
    }
    found
}
