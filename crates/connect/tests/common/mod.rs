//! The boards to test on, and what KiCad says about them.
#![allow(dead_code)]

pub mod sketch;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_connect::ItemId;
use ecad_kicad::{LoadedBoard, load_board};
use ecad_model::Source;
use serde_json::Value;

pub fn corpus() -> PathBuf {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"))
        .join("kicad")
}

/// Every board in some folders of the corpus, by its path within the corpus. `ONLY` picks those
/// with a word in their name.
pub fn boards(folders: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let mut open: Vec<_> = folders.iter().map(|f| corpus().join(f)).collect();
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|e| e == "kicad_pcb") {
                let name = path.strip_prefix(corpus()).unwrap();
                found.push(name.to_str().unwrap().to_owned());
            }
        }
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    found.retain(|name| name.contains(&only));
    found.sort();
    found
}

pub fn load(name: &str) -> LoadedBoard {
    load_board(&corpus().join(name)).unwrap()
}

/// What KiCad's design rule check says, with its usual settings. `None` when it cannot open the
/// board. `$KICAD_CLI` can give the place of KiCad's program. Reports are kept in the target folder, as all of them together take over an hour to make.
pub fn report(name: &str) -> Option<Value> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("connect-drc");
    std::fs::create_dir_all(&folder).unwrap();
    let report = folder.join(name.replace(['/', ' '], "_") + ".json");
    if !report.exists() {
        // Without its project, so that nothing is turned off. The corpus itself is never written to.
        let board = folder.join(format!("{}.kicad_pcb", std::process::id()));
        std::fs::copy(corpus().join(name), &board).unwrap();
        let usual = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
        let mut command = Command::new(std::env::var_os("KICAD_CLI").unwrap_or(usual.into()));
        command.env("KICAD_CONFIG_HOME", &folder);
        command.args("pcb drc --format json --severity-all --all-track-errors -o".split(' '));
        command.arg(&report).arg(&board).output().expect("KiCad is not here");
        std::fs::remove_file(board).unwrap();
    }
    serde_json::from_slice(&std::fs::read(report).ok()?).ok()
}

/// The items of a report by their uuid. Old boards have none, and then this is empty.
pub fn by_uuid(loaded: &LoadedBoard) -> HashMap<String, Vec<ItemId>> {
    let mut found: HashMap<String, Vec<ItemId>> = HashMap::new();
    let mut add = |src: Source, item: ItemId| {
        let node = src.and_then(|src| loaded.tree.node(src)).unwrap();
        let uuid = node.get("uuid").or_else(|| node.get("tstamp"));
        if let Some(uuid) = uuid.and_then(|u| u.arg(0)) {
            found.entry(uuid.text().into_owned()).or_default().push(item);
        }
    };
    let board = &loaded.board;
    (0..)
        .zip(board.tracks.iter())
        .for_each(|(i, t)| add(t.src, ItemId::Track(i)));
    (0..)
        .zip(board.vias.iter())
        .for_each(|(i, v)| add(v.src, ItemId::Via(i)));
    (0..)
        .zip(board.shapes.iter())
        .for_each(|(i, s)| add(s.src, ItemId::Shape(i)));
    for (footprint, f) in board.footprints.iter().enumerate() {
        for (pad, p) in f.pads.iter().enumerate() {
            add(p.src, ItemId::Pad { footprint, pad });
        }
        for (shape, s) in f.shapes.iter().enumerate() {
            add(s.src, ItemId::Drawn { footprint, shape });
        }
    }
    for (zone, z) in board.zones.iter().enumerate() {
        for fill in 0..z.fills.len() {
            add(z.src, ItemId::Fill { zone, fill });
        }
    }
    found
}
