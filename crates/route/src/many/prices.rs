//! What makes one way dearer than another.

use super::grid::{Grid, Place};
use super::way::Way;

/// All in steps of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Prices {
    pub via: f32,
    /// What a step costs on each layer.
    pub layers: Vec<f32>,
    pub turn: f32,
    /// How many times more a narrow step costs.
    pub narrow: f32,
    /// What a via costs more that is so near a pad of its net that solder may run off to it.
    pub near_pad: f32,
    /// What each change of width costs, and a small via more than a usual one.
    pub change: f32,
}

impl Prices {
    /// What a way costs with nothing in its way, as the search counts it. `kept` says how many times more a step to a
    /// place costs.
    pub fn of(&self, way: &Way, grid: &Grid, kept: impl Fn(Place) -> f32) -> f32 {
        let mut price = 0.0;
        let mut before = None;
        for pair in way.0.windows(2) {
            let ((from, ax, ay), (to, bx, by)) = (grid.split(pair[0].place()), grid.split(pair[1].place()));
            let by = (bx - ax, by - ay);
            if by == (0, 0) {
                let is_via = from != to;
                let is_change = pair[0].is_narrow() != pair[1].is_narrow();
                let changes = u8::from(is_change) + u8::from(is_via && pair[1].is_through_small());
                price += f32::from(changes) * self.change + if is_via { self.via } else { 0.0 };
                before = None;
                continue;
            }
            let length = (by.0 as f32).hypot(by.1 as f32);
            let times = if pair[0].is_narrow() { self.narrow } else { 1.0 };
            price += length * times * self.layers[from] * kept(pair[1].place());
            if before.is_some_and(|before| before != by) {
                price += self.turn;
            }
            before = Some(by);
        }
        price
    }
}
