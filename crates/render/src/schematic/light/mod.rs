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
    /// Everything that turns gold.
    pub(super) gold: Drawing,
}

impl SheetScene {
    /// The wires and pins of a net here, as straight lines. None before the nets are known.
    pub(super) fn lines_of(&self, net: Net) -> Vec<(Point, Point)> {
        let found = Found::on(&self.page(), &[net]);
        let pins = found.pins.iter().filter(|pin| pin.visible);
        let wires = found.wires.iter().map(|&(a, b, _)| (a, b));
        wires.chain(pins.map(|pin| (pin.at, pin.end))).collect()
    }

    /// Lights nets from the place that was clicked, or from any pin when there was none.
    /// It covers this sheet: make one for the scene of each other sheet the net is on.
    pub fn light(&self, nets: &[Net], from: Option<Point>) -> SheetLight {
        let page = self.page();
        let found = Found::on(&page, nets);
        let start = found.start(from).unwrap_or(self.origin);
        let travel = found.travel(start);
        let (gold, around) = found.gold(&page, &travel, (self.origin, self.style.lettering));
        SheetLight {
            nets: nets.to_vec(),
            reach: travel.reach,
            around,
            gold,
        }
    }
}
