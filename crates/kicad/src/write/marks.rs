//! What the model keeps by an item's number, as its types have no field for it.

use std::sync::Arc;

use ecad_model::*;

use crate::Tree;

/// Finds the drawings and texts that are locked, and the texts of parts that need not stay readable.
pub(crate) fn read_marks(tree: &Tree, board: &mut Board) {
    let node = |src: Source| tree.node(src?);
    let drawn = board
        .shapes
        .iter()
        .map(|s| s.src)
        .chain(board.texts.iter().map(|t| t.src));
    let on_parts = |f: &Footprint| {
        let texts = f.properties.iter().filter_map(|p| p.text.as_ref()).chain(&f.texts);
        texts.map(|t| t.src).collect::<Vec<_>>()
    };
    let part_texts: Vec<Source> = board.footprints.iter().flat_map(|f| on_parts(f)).collect();
    let is_locked = |src: &u32| {
        let mut words = node(Some(*src)).into_iter().flat_map(|n| n.args());
        words.any(|w| w.word() == b"locked" && w.is_on())
    };
    let is_free = |src: &u32| {
        let n = node(Some(*src));
        // Only plain texts are kept readable, and not those of text boxes, tables and dimensions.
        if n.is_some_and(|n| !matches!(n.head(), b"fp_text" | b"property")) {
            return true;
        }
        // Files from before KiCad 8 have the word behind the angle.
        let old = n.and_then(|n| n.get("at")).is_some_and(|at| at.has("unlocked"));
        old || n.is_some_and(|n| n.args().any(|w| w.word() == b"unlocked" && w.is_on()))
    };
    board.locked = Arc::new(
        drawn
            .chain(part_texts.iter().copied())
            .flatten()
            .filter(is_locked)
            .collect(),
    );
    board.free_texts = Arc::new(part_texts.iter().copied().flatten().filter(is_free).collect());
}
