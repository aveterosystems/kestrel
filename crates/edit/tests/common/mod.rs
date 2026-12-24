//! Boards to edit. `compare` tells them apart and `dice` makes up changes to them.
#![allow(dead_code)]

pub mod compare;
pub mod dice;
/// Where the corpus is and how to ask KiCad, as the tests of the file crate do it.
#[path = "../../../kicad/tests/common/mod.rs"]
mod files;

use std::path::{Path, PathBuf};

use ecad_edit::*;
use ecad_kicad::{LoadedBoard, load_board};
use ecad_model::*;
pub use files::*;

pub fn small() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/small.kicad_pcb")
}

pub fn load(path: &Path) -> LoadedBoard {
    load_board(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every board of the corpus that is meant to be read, or those with `ONLY` in their name.
pub fn boards() -> Vec<PathBuf> {
    let only = std::env::var("ONLY").unwrap_or_default();
    let roots = ["demos", "qa/data/pcbnew"].map(|folder| corpus().join(folder));
    // One of them is not a board at all.
    let mut found = files(&roots, |name| {
        name.ends_with(".kicad_pcb") && name != "fakeboard.kicad_pcb"
    });
    found.retain(|path| path.to_string_lossy().contains(&only));
    found
}

pub fn all_items(b: &Board) -> Vec<Item> {
    fn numbered<T>(list: &[T], kind: fn(u32) -> Item) -> impl Iterator<Item = Item> {
        (0..list.len() as u32).map(kind)
    }
    let whole = numbered(&b.tracks, Item::Track)
        .chain(numbered(&b.vias, Item::Via))
        .chain(numbered(&b.zones, Item::Zone))
        .chain(numbered(&b.footprints, Item::Footprint))
        .chain(numbered(&b.shapes, Item::Shape))
        .chain(numbered(&b.texts, Item::Text));
    let texts = (0..).zip(&*b.footprints).flat_map(|(f, part)| {
        let drawn = (0..).zip(&part.properties).filter(|(_, p)| p.text.is_some());
        drawn.map(move |(p, _)| Item::Property(f, p))
    });
    whole.chain(texts).collect()
}
