//! Where a search may go on from a place, and for how much.

use std::f32::consts::SQRT_2;

use super::grid::{Grid, Place, WAYS, Window};
use super::pours::Pours;
use super::prices::Prices;
use super::seek::{CHANGED, Errand, FROM_LAYER, Seeker};
use super::traffic::Traffic;
use super::walls::{FREE, Owner, Walls, owner};

/// What a search looks at and does not change.
pub(super) struct Field<'a> {
    pub grid: &'a Grid,
    pub walls: &'a Walls,
    pub pours: &'a Pours,
    pub traffic: &'a Traffic,
    pub prices: &'a Prices,
}

/// One brush of the net, wide or narrow.
struct Lane<'a> {
    owner: &'a [Owner],
    ways: &'a [u8],
    others: &'a [u16],
    /// How many times more a step costs.
    times: f32,
}

pub(super) struct Look<'a> {
    on: &'a Field<'a>,
    window: Window,
    pressure: Option<f32>,
    me: Owner,
    lanes: [Lane<'a>; 2],
    via_owner: &'a [Owner],
    via_others: &'a [u16],
    goal: Window,
    /// Whether a layer has none of the goals, so that at least one via is still to come.
    is_off: Vec<bool>,
    least: f32,
}

impl<'a> Look<'a> {
    pub fn new(on: &'a Field<'a>, errand: &Errand) -> Self {
        let own = errand.own;
        let lane = |brush: usize, times: f32| Lane {
            owner: &on.walls.tracks[brush].owner,
            ways: &on.walls.tracks[brush].ways,
            others: on.traffic.on_track(brush),
            times,
        };
        let mut is_off = vec![true; on.grid.layers.len()];
        errand
            .to
            .places
            .iter()
            .for_each(|&place| is_off[on.grid.split(place).0] = false);
        let of_pours = errand.to.pours.iter().filter_map(|&pour| on.pours.reach(pour));
        of_pours.for_each(|(layer, _)| is_off[layer] = false);
        Self {
            window: errand.window,
            pressure: errand.pressure,
            me: owner(own.net),
            lanes: [
                lane(own.wide, 1.0),
                lane(own.narrow.map_or(own.wide, |(narrow, _)| narrow), on.prices.narrow),
            ],
            via_owner: &on.walls.vias[own.via],
            via_others: on.traffic.on_via(own.via),
            goal: errand.to.window(on.grid, on.pours),
            is_off,
            least: on.prices.layers.iter().copied().fold(f32::MAX, f32::min),
            on,
        }
    }

    /// The least that is still to pay from a place on.
    pub fn left(&self, place: Place) -> f32 {
        let (layer, x, y) = self.on.grid.split(place);
        let beside = |at: i32, least: i32, most: i32| (least - at).max(at - most).max(0) as f32;
        let across = beside(x, self.goal.left, self.goal.right);
        let down = beside(y, self.goal.top, self.goal.bottom);
        let straight = (across - down).abs() + SQRT_2 * across.min(down);
        let via = if self.is_off[layer] { self.on.prices.via } else { 0.0 };
        straight * self.least + via
    }

    fn is_open(&self, owner: Owner) -> bool {
        owner == FREE || owner == self.me
    }

    /// How many times more a place costs with that many others there. `None` when they are walls.
    fn crowd(&self, others: u16) -> Option<f32> {
        match self.pressure {
            Some(pressure) => Some(1.0 + pressure * f32::from(others)),
            None => (others == 0).then_some(1.0),
        }
    }

    pub fn start(&self, place: Place, state: u32, memory: &Seeker) -> Option<f32> {
        let (_, x, y) = self.on.grid.split(place);
        let lane = &self.lanes[state as usize];
        let n = place as usize;
        if !self.window.has(x, y) || !self.is_open(lane.owner[n]) || !memory.may_be(state, place) {
            return None;
        }
        Some(self.on.traffic.history[n] + self.crowd(lane.others[n])? - 1.0)
    }

    pub fn go_on(&self, memory: &mut Seeker, state: u32, place: Place, cost: f32, has_narrow: bool) {
        let grid = self.on.grid;
        let all = grid.len() as u32;
        let (layer, x, y) = grid.split(place);
        let lane = &self.lanes[state as usize];
        let came = memory.came(state * all + place);
        let ways = lane.ways[place as usize];
        for (n, (dx, dy)) in WAYS.into_iter().enumerate() {
            let (to_x, to_y) = (x + dx, y + dy);
            if ways & (1 << n) == 0 || !self.window.has(to_x, to_y) {
                continue;
            }
            let to = grid.place(layer, to_x, to_y);
            let at = to as usize;
            if !self.is_open(lane.owner[at]) || !memory.may_be(state, to) {
                continue;
            }
            let Some(crowd) = self.crowd(lane.others[at]) else {
                continue;
            };
            let length = if n < 4 { 1.0 } else { SQRT_2 };
            let turn = if came < 8 && came != n as u8 {
                self.on.prices.turn
            } else {
                0.0
            };
            let price =
                length * lane.times * self.on.prices.layers[layer] * (1.0 + self.on.traffic.history[at]) * crowd;
            let cost = cost + price + turn;
            memory.reach(state * all + to, cost, n as u8, self.left(to));
        }
        if has_narrow && came != CHANGED {
            let other = &self.lanes[1 - state as usize];
            let crowd = self.crowd(other.others[place as usize]);
            if let Some(crowd) =
                crowd.filter(|_| self.is_open(other.owner[place as usize]) && memory.may_be(1 - state, place))
            {
                let cost = cost + self.on.prices.change * crowd;
                memory.reach((1 - state) * all + place, cost, CHANGED, self.left(place));
            }
        }
        self.change_layer(memory, state, place, cost);
    }

    fn change_layer(&self, memory: &mut Seeker, state: u32, place: Place, cost: f32) {
        let grid = self.on.grid;
        let (all, sheet) = (grid.len() as u32, grid.sheet() as u32);
        let spot = place % sheet;
        let at = spot as usize;
        let layers = grid.layers.len() as u32;
        if layers < 2 || !self.is_open(self.via_owner[at]) || !memory.may_drill(spot) {
            return;
        }
        let Some(crowd) = self.crowd(self.via_others[at]) else {
            return;
        };
        let lane = &self.lanes[state as usize];
        let history: f32 = (0..layers)
            .map(|layer| self.on.traffic.history[(layer * sheet + spot) as usize])
            .sum();
        let price = self.on.prices.via * (1.0 + history / layers as f32);
        let from = (place / sheet) as u8;
        for layer in (0..layers).filter(|&layer| layer != u32::from(from)) {
            let to = layer * sheet + spot;
            // The track that goes on from the via has to keep its distance there too.
            let on = self.crowd(lane.others[to as usize]);
            if let Some(on) = on.filter(|_| self.is_open(lane.owner[to as usize]) && memory.may_be(state, to)) {
                let cost = cost + price * crowd.max(on);
                memory.reach(state * all + to, cost, FROM_LAYER + from, self.left(to));
            }
        }
    }
}
