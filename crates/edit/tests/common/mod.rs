//! Boards to edit. `compare` tells them apart and `dice` makes up changes to them.
#![allow(dead_code)]

pub mod compare;
pub mod dice;
/// Where the corpus is and how to ask KiCad, as the tests of the file crate do it.
#[path = "../../../kicad/tests/common/mod.rs"]
mod files;

use std::path::{Path, PathBuf};

use compare::assert_same;
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, load_board, write_board};
use ecad_model::*;
pub use files::*;

pub fn small() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/small.kicad_pcb")
}

/// The same board with what few boards have: copper that differs from layer to layer, and so on.
pub fn rare() -> PathBuf {
    small().with_file_name("rare.kicad_pcb")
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

pub fn history() -> History {
    History::new(load(&small()).board)
}

pub const R1: Item = Item::Footprint(0);
pub const J1: Item = Item::Footprint(1);

pub fn part<'a>(b: &'a Board, name: &str) -> &'a Footprint {
    b.footprints.iter().find(|f| f.reference() == name).unwrap()
}

/// Applies a command, and checks that undoing and redoing it gives the very same boards.
pub fn step(h: &mut History, command: Command) -> Outcome {
    let before = h.board().clone();
    let outcome = h.apply(&command).unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let after = h.board().clone();
    if !outcome.change.is_empty() {
        let back = h.undo().unwrap();
        assert_same(h.board(), &before);
        assert_eq!((back.before, back.after), (outcome.change.after, outcome.change.before));
        assert_eq!(h.redo().unwrap(), outcome.change);
    }
    assert_same(h.board(), &after);
    outcome
}

pub fn written(loaded: &LoadedBoard, board: &Board) -> String {
    String::from_utf8(write_board(loaded, board).unwrap().to_bytes().into_owned()).unwrap()
}

pub fn edited(loaded: &LoadedBoard, commands: &[Command]) -> Board {
    let mut h = History::new(loaded.board.clone());
    for c in commands {
        h.apply(c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    }
    h.board().clone()
}
