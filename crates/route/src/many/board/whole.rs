//! The layers that are kept whole. The current of every track and supply comes back in the copper beneath it. Where
//! another track cuts that copper it has to go round, and the loop that this makes radiates (Ott, *Electromagnetic
//! Compatibility Engineering*, 2009, chapter 16).

use ecad_connect::ground_layers;
use ecad_model::{Board, CopperUse, LayerId, LayerKind};

use crate::many::board::grid::Grid;
use crate::many::board::kept::is_plane;

/// Each inner layer that is ground or has another area over most of it. Without any it is the side that is ground, but
/// not if it has more pads than the other, as tracks have to be there.
pub(in crate::many) fn layers(board: &Board, grid: &Grid) -> Vec<LayerId> {
    let copper: Vec<LayerId> = board.copper().collect();
    let [top, inner @ .., bottom] = &copper[..] else {
        return Vec::new();
    };
    let pads = |layer: LayerId| {
        let all = board.footprints.iter().flat_map(|part| &part.pads);
        all.filter(|pad| pad.layers.contains(layer)).count()
    };
    let is_free = |layer: &LayerId| match layer {
        side if side == top => pads(*top) < pads(*bottom),
        side if side == bottom => pads(*bottom) < pads(*top),
        _ => true,
    };
    let mut whole = ground_layers(board);
    whole.retain(is_free);
    let is_plane = |layer: &&LayerId| is_marked(board, **layer) || has_plane(board, grid, **layer);
    whole.extend(inner.iter().filter(is_plane));
    whole
}

/// Whether it is an inner layer that is marked for power. On the outside there are pads and tracks in any case.
pub(in crate::many) fn is_marked(board: &Board, layer: LayerId) -> bool {
    let layer_use = board.layers.get(layer.0 as usize).map(|layer| layer.kind);
    layer_use == Some(LayerKind::Copper(CopperUse::Power)) && !is_outside(board, layer)
}

/// Whether it is the first or the last copper layer.
pub(in crate::many) fn is_outside(board: &Board, layer: LayerId) -> bool {
    board.copper().next() == Some(layer) || board.copper().last() == Some(layer)
}

/// Whether an area covers most of the board there. A small one only costs those that go through it.
pub(in crate::many) fn has_plane(board: &Board, grid: &Grid, layer: LayerId) -> bool {
    let mut areas = board.zones.iter().filter(|zone| zone.layers.contains(layer));
    areas.any(|zone| zone.keepout.is_none() && !zone.teardrop && is_plane(zone, grid))
}
