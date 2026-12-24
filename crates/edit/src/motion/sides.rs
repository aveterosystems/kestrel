//! Which layer is opposite which, looked up once for a whole command.
//!
//! What has a side is ported from `BOARD_ITEM::IsSideSpecific` in KiCad's `pcbnew/board_item.cpp`.
//! Copyright (C) 2012 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use ecad_model::*;

/// The other side of every layer of a board.
#[derive(Default)]
pub(crate) struct Sides {
    opposite: Vec<LayerId>,
    /// Layers that belong to a side, or are copper. Text on them is mirrored when it is turned over.
    has_side: LayerSet,
}

impl Sides {
    pub fn of(board: &Board) -> Self {
        let has_side = |l: &Layer| !matches!(l.kind, LayerKind::User | LayerKind::Edge | LayerKind::Margin);
        let layers = || (0u8..).map(LayerId).zip(&*board.layers);
        Self {
            opposite: layers().map(|(id, _)| board.opposite(id)).collect(),
            has_side: layers().filter(|(_, l)| has_side(l)).map(|(id, _)| id).collect(),
        }
    }

    pub fn opposite(&self, layer: LayerId) -> LayerId {
        self.opposite.get(layer.0 as usize).copied().unwrap_or(layer)
    }

    pub fn has_side(&self, layer: LayerId) -> bool {
        self.has_side.contains(layer)
    }
}
