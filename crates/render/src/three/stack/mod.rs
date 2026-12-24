//! The board from top to bottom: how high every layer lies and what colour it is.
//!
//! - `slabs`: how thick each layer is
//! - `colours`: what mask, printing and bare copper look like

mod colours;
mod slabs;
#[cfg(test)]
mod tests;

use ecad_model::*;

use crate::colour::{Colour, rgb};

/// Copper on the wall of a plated hole, in millimetres.
pub const PLATING: f64 = 0.025;
/// Solder paste as printed, in millimetres.
pub const PASTE: f64 = 0.1;

/// What a layer is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    Mask,
    /// Which of the copper layers this is, from the top.
    Copper(usize),
    Core,
    Prepreg,
}

/// One layer between two heights, in millimetres up from the middle of the laminate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    pub sheet: Sheet,
    pub top: f64,
    pub bottom: f64,
}

/// What covers bare copper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Gold,
    Tin,
    Silver,
    Copper,
}

/// All layers of a board.
#[derive(Clone, Debug)]
pub struct Stack {
    /// From the top down, without gaps.
    pub slabs: Vec<Slab>,
    /// The board's layers of copper, from the top.
    pub copper: Vec<LayerId>,
    /// Mask and printing, top and bottom.
    pub mask: [Colour; 2],
    pub silk: [Colour; 2],
    pub finish: Finish,
}

impl Stack {
    /// The stack in the board's file, or an even one if that has none or not all of the copper.
    pub fn new(board: &Board) -> Self {
        let colour = |kind: LayerKind, side: Side, plain: Colour| {
            let is_it = |name: &str| {
                let own = board.layers.iter().find(|l| &*l.name == name);
                own.is_some_and(|l| l.kind == kind && l.side == side)
            };
            let found = board.stackup.iter().find(|s| is_it(&s.name));
            colours::named(found.and_then(|s| s.colour.as_deref()), plain)
        };
        let both = |kind, plain| [Side::Top, Side::Bottom].map(|side| colour(kind, side, plain));
        let copper: Vec<LayerId> = board.copper().collect();
        Self {
            slabs: slabs::slabs(board, &copper),
            copper,
            mask: both(LayerKind::Mask, rgb(0x0b5a33)),
            silk: both(LayerKind::Silk, rgb(0xf1f3f2)),
            finish: colours::finish(board.finish.as_deref()),
        }
    }

    /// The top and bottom of a copper layer.
    pub fn copper_at(&self, i: usize) -> [f64; 2] {
        let found = self.slabs.iter().find(|s| s.sheet == Sheet::Copper(i));
        found.map_or([0.0; 2], |s| [s.top, s.bottom])
    }

    /// The top and bottom of the bare laminate, without outer copper and mask.
    pub fn laminate(&self) -> [f64; 2] {
        let mut inner = self
            .slabs
            .iter()
            .filter(|s| matches!(s.sheet, Sheet::Core | Sheet::Prepreg));
        let top = inner.next().map_or(0.0, |s| s.top);
        [top, inner.next_back().map_or(-top, |s| s.bottom)]
    }

    /// Where parts stand: on the outer copper of either side.
    pub fn lands(&self) -> [f64; 2] {
        if self.copper.is_empty() {
            return self.faces();
        }
        [self.copper_at(0)[0], self.copper_at(self.copper.len() - 1)[1]]
    }

    /// The faces of the board where there is copper under the mask.
    pub fn faces(&self) -> [f64; 2] {
        let of = |s: Option<&Slab>, f: fn(&Slab) -> f64| s.map_or(0.0, f);
        [of(self.slabs.first(), |s| s.top), of(self.slabs.last(), |s| s.bottom)]
    }

    /// From one face to the other, in millimetres.
    pub fn thickness(&self) -> f64 {
        let [a, b] = self.faces();
        a - b
    }
}
