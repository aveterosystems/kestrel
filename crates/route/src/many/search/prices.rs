//! What makes one way dearer than another.

use std::collections::BTreeSet;

use ecad_model::NetId;

use crate::many::board::grid::{Grid, Place};
use crate::many::search::way::Way;
use crate::many::widths::brushes::Own;

/// All in steps of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::many) struct Prices {
    pub via: f32,
    /// What a step costs on each layer.
    pub layers: Vec<f32>,
    /// The grounds that a layer is kept whole for, and what a step of theirs costs on each layer.
    pub grounds: (BTreeSet<NetId>, Vec<f32>),
    /// What a turn by 45 degrees costs.
    pub turn: f32,
    /// How many times more a narrow step costs.
    pub narrow: f32,
    /// What a via costs more that is so near a pad of its net that solder may run off to it.
    pub near_pad: f32,
    /// What each change of width costs, and a small via more than a usual one.
    pub change: f32,
}

impl Prices {
    /// What a step of a net costs on each layer.
    pub fn layers_of(&self, net: NetId) -> &[f32] {
        let (grounds, layers) = &self.grounds;
        if grounds.contains(&net) { layers } else { &self.layers }
    }

    /// What a via of a net costs.
    pub fn via_of(&self, own: &Own, grid: &Grid) -> f32 {
        let most = own.via_worth.map_or(f32::MAX, |most| most as f32 / grid.step as f32);
        self.via.min(most)
    }

    /// What a way costs with nothing in its way, as the search counts it. `kept` says how many times more a step to a
    /// place costs.
    pub fn of(&self, own: &Own, way: &Way, grid: &Grid, kept: impl Fn(Place) -> f32) -> f32 {
        let (mut price, via) = (0.0, self.via_of(own, grid));
        let mut before = None;
        for pair in way.0.windows(2) {
            let ((from, ax, ay), (to, bx, by)) = (grid.split(pair[0].place()), grid.split(pair[1].place()));
            let by = (bx - ax, by - ay);
            if by == (0, 0) {
                let is_via = from != to;
                let is_change = pair[0].is_narrow() != pair[1].is_narrow();
                let changes = u8::from(is_change) + u8::from(is_via && pair[1].is_through_small());
                price += f32::from(changes) * self.change + if is_via { via } else { 0.0 };
                before = None;
                continue;
            }
            let length = (by.0 as f32).hypot(by.1 as f32);
            let times = if pair[0].is_narrow() { self.narrow } else { 1.0 };
            price += length * times * self.layers_of(own.net)[from] * kept(pair[1].place());
            price += before.map_or(0.0, |before| self.turn * sharp(before, by));
            before = Some(by);
        }
        price
    }
}

/// How many times the price of a turn by 45 degrees one costs: a right angle costs more than two of those, and a sharp
/// one, which traps acid when the board is etched, more again.
pub(in crate::many) fn sharp(from: (i32, i32), to: (i32, i32)) -> f32 {
    let along = from.0 * to.0 + from.1 * to.1;
    match along.signum() {
        _ if from == to => 0.0,
        1 => 1.0,
        0 => 3.0,
        _ => 8.0,
    }
}
