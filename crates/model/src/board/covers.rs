//! What closes the holes of vias.

use crate::{Board, LayerKind, Side, Via};

/// How the hole of a via is closed. On a via `None` means as the board has it, and on the board as KiCad gives it
/// to a new one: mask runs over all vias, and nothing else is done to them.
///
/// Pairs are for the top and the bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    /// Solder mask runs over it.
    pub tented: [Option<bool>; 2],
    /// A second coat lies over the mask.
    pub covered: [Option<bool>; 2],
    /// Something is pressed into its end.
    pub plugged: [Option<bool>; 2],
    /// It is full of resin or copper.
    pub filled: Option<bool>,
    /// Copper is plated over what fills it.
    pub capped: Option<bool>,
}

impl Cover {
    /// This, and what `usual` says where this says nothing.
    pub fn or(self, usual: Self) -> Self {
        let sides = |own: [Option<bool>; 2], usual: [Option<bool>; 2]| [own[0].or(usual[0]), own[1].or(usual[1])];
        Self {
            tented: sides(self.tented, usual.tented),
            covered: sides(self.covered, usual.covered),
            plugged: sides(self.plugged, usual.plugged),
            filled: self.filled.or(usual.filled),
            capped: self.capped.or(usual.capped),
        }
    }

    /// The same once the board is turned over.
    pub fn turned_over(mut self) -> Self {
        self.tented.reverse();
        self.covered.reverse();
        self.plugged.reverse();
        self
    }
}

impl Board {
    /// Whether a via comes out on this side of the board.
    pub fn reaches(&self, via: &Via, side: Side) -> bool {
        let at_side = |l: crate::LayerId| {
            let layer = self.layers.get(l.0 as usize);
            layer.is_some_and(|l| l.side == side && matches!(l.kind, LayerKind::Copper(_)))
        };
        side != Side::Inner && (at_side(via.span.0) || at_side(via.span.1))
    }

    /// Whether a via comes out on this side and no solder mask runs over it.
    pub fn is_bare(&self, via: &Via, side: Side) -> bool {
        let tented = via.cover.or(self.cover).tented;
        let tented = tented[(side == Side::Bottom) as usize].unwrap_or(true);
        !tented && self.reaches(via, side)
    }
}
