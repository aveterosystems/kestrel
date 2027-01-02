//! What makes one way dearer than another.

use std::collections::BTreeSet;

use ecad_model::NetId;

use crate::many::board::grid::{Grid, WAYS};
use crate::many::search::way::{Step, Way};
use crate::many::widths::brushes::Own;

/// What a slanted step costs. It is 1.4 long, and going across and then down is 2. A little more than that has tracks run
/// level and upright, with slants where they are led round something. By length alone 30 to 40 % of our long runs were
/// slanted, and 21 % are in the middle one of 34 boards that people laid out.
pub(in crate::many) const SLANT: f32 = 2.05;
/// The same for the supplies with a side of their own. Such a broad run slantwise cuts that side in two, so it goes
/// along the edge or straight across, with a slant only at its corners.
const SLANT_OF_TRUNK: f32 = 3.0;

/// All in steps of the grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::many) struct Prices {
    pub via: f32,
    /// What a step costs on each layer.
    pub layers: Vec<f32>,
    /// The grounds that a layer is kept whole for, and what a step of theirs costs on each layer.
    pub grounds: (BTreeSet<NetId>, Vec<f32>),
    /// The supplies with a side of their own, and what a step of theirs costs on each layer.
    pub trunks: (BTreeSet<NetId>, Vec<f32>),
    /// What a slanted step costs: [`SLANT`], or its length on a full board.
    pub slant: f32,
    /// What a turn by 45 degrees costs.
    pub turn: f32,
    /// How many times more a narrow step costs.
    pub narrow: f32,
    /// Whether nets that may be narrow anywhere are so everywhere for now. With both widths to choose from, nets take
    /// several times as long to make room for each other.
    pub is_wide_later: bool,
    /// How many times more a step costs that doesn't lead straight out of a pad.
    pub askew: f32,
    /// What a via costs more that is so near a pad of its net that solder may run off to it.
    pub near_pad: f32,
    /// What each change of width costs, and a small via more than a usual one.
    pub change: f32,
}

impl Prices {
    /// What a step of a net costs on each layer.
    pub fn layers_of(&self, net: NetId) -> &[f32] {
        let own = [&self.grounds, &self.trunks]
            .into_iter()
            .find(|(nets, _)| nets.contains(&net));
        own.map_or(&self.layers, |(_, layers)| layers)
    }

    /// What a step of a net that way costs in the open.
    pub fn length(&self, net: NetId, way: (i32, i32)) -> f32 {
        match way.0 != 0 && way.1 != 0 {
            true if self.trunks.0.contains(&net) => SLANT_OF_TRUNK,
            true => self.slant,
            false => 1.0,
        }
    }

    /// Whether a net has only its narrower track for now.
    pub fn stays_narrow(&self, own: &Own) -> bool {
        self.is_wide_later && own.is_narrow_anywhere()
    }

    /// How many times more a narrow step of a net costs.
    pub fn narrow_of(&self, own: &Own) -> f32 {
        if self.stays_narrow(own) { 1.0 } else { self.narrow }
    }

    /// What a way costs with nothing in its way, as the search counts it. `more` says how many times more a step
    /// to a place costs that goes one of the ways.
    pub fn of(&self, own: &Own, way: &Way, grid: &Grid, more: impl Fn(Step, usize) -> f32) -> f32 {
        let (mut price, via) = (0.0, self.via);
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
            let way = WAYS.iter().position(|way| *way == by).unwrap_or(0);
            let length = self.length(own.net, by);
            let times = if pair[0].is_narrow() { self.narrow_of(own) } else { 1.0 };
            price += length * times * self.layers_of(own.net)[from] * more(pair[1], way);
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
