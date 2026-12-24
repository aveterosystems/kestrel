//! What kind of layer a layer of a board is.

use ecad_model::*;

use crate::flat::palette::THROUGH;

/// One bit for each copper layer, from the top.
pub(crate) fn copper_mask(board: &Board, layers: LayerSet) -> u32 {
    board
        .copper()
        .take(32)
        .enumerate()
        .fold(0, |m, (i, l)| m | u32::from(layers.contains(l)) << i)
}

pub(crate) fn is_copper(board: &Board, l: LayerId) -> bool {
    board
        .layers
        .get(l.0 as usize)
        .is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
}

pub(crate) fn is_edge(board: &Board, l: LayerId) -> bool {
    board
        .layers
        .get(l.0 as usize)
        .is_some_and(|l| l.kind == LayerKind::Edge)
}

/// Whether a layer exists. A damaged file can name one that does not.
pub(crate) fn exists(board: &Board, l: LayerId) -> bool {
    (l.0 as usize) < board.layers.len().min(THROUGH)
}
