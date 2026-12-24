//! Which layer lies over which.

use ecad_model::*;

use crate::{
    board::View,
    flat::palette::{BOARD, THROUGH, VIAS},
};

/// Layers from the furthest to the nearest, as the board is seen.
pub(super) fn order(board: &Board, view: &View) -> Vec<usize> {
    let near = if view.camera.flipped { Side::Bottom } else { Side::Top };
    let depth = |i: usize| if view.camera.flipped { i as i32 } else { -(i as i32) };
    let mut all: Vec<((i32, i32), usize)> = vec![((0, 0), BOARD), ((11, 0), THROUGH), ((12, 0), VIAS)];
    let copper: Vec<LayerId> = board.copper().collect();
    for (i, l) in board.layers.iter().take(THROUGH).enumerate() {
        let active = view.active.0 as usize == i;
        let far = l.side != near && l.side != Side::Inner;
        let rank = match l.kind {
            LayerKind::Copper(_) if active => 7,
            LayerKind::Copper(_) => 6,
            LayerKind::Edge => 19,
            _ if active => 18,
            LayerKind::Fab => [14, 1][far as usize],
            LayerKind::Courtyard => [15, 2][far as usize],
            LayerKind::Silk => [13, 3][far as usize],
            LayerKind::Paste => [9, 4][far as usize],
            LayerKind::Adhesive => [10, 4][far as usize],
            LayerKind::Mask => [8, 5][far as usize],
            LayerKind::Margin => 16,
            LayerKind::User => 17,
        };
        let place = copper.iter().position(|c| c.0 as usize == i).unwrap_or(i);
        all.push(((rank, depth(place)), i));
    }
    all.sort_unstable();
    all.into_iter().map(|l| l.1).collect()
}
