//! How light travels along a net's wires from the place that was clicked.
//!
//! - `found`: the wires, pins and names on the lit nets, and where the light starts
//! - `paths`: the ways light can go, and how far it is to each place
//! - `gold`: everything that turns gold, with when the light gets there

mod found;
mod gold;
mod paths;

use ecad_model::*;
use ecad_nets::Net;

use super::{SheetScene, steps::Drawing};
use crate::flat::prims::Prim;
use found::Found;

/// Lit nets, ready to draw. Make one with [`SheetScene::light`] away from the drawing thread.
#[derive(Debug, Default)]
pub struct SheetLight {
    /// What was lit.
    pub nets: Vec<Net>,
    /// The furthest the light goes, in nanometres.
    pub reach: f64,
    /// Symbols on the net in their own colours, over the dimmed sheet.
    pub(super) around: Drawing,
    /// Wires for the glow, with how far the light is at each end.
    pub(super) glow: Vec<Prim>,
    /// Everything that turns gold.
    pub(super) gold: Drawing,
}

impl SheetScene {
    /// Lights nets from the place that was clicked, or from any pin when there was none.
    /// It covers this sheet: make one for the scene of each other sheet the net is on.
    pub fn light(&self, nets: &[Net], from: Option<Point>) -> SheetLight {
        let page = self.page();
        let found = Found::on(&page, nets);
        let start = found.start(from).unwrap_or(self.origin);
        let travel = found.travel(start);
        let glow = found.glow(&travel, self.origin);
        let (gold, around) = found.gold(&page, &travel, &glow, (self.origin, self.style.lettering));
        SheetLight {
            nets: nets.to_vec(),
            reach: travel.reach,
            around,
            glow,
            gold,
        }
    }
}
