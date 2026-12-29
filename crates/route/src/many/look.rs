//! Where a search may go on from a place, and for how much.

use std::f32::consts::SQRT_2;

use super::chain::Longest;
use super::grid::{Grid, Place, WAYS, Window};
use super::kept::Kept;
use super::pours::Pours;
use super::prices::{Prices, sharp};
use super::seek::{AND_WIDTH, CHANGED, Errand, FROM_LAYER, SMALL_VIA, Seeker};
use super::traffic::Traffic;
use super::walls::{FREE, Owner, Walls, owner};

/// What a search looks at and does not change.
pub(super) struct Field<'a> {
    pub grid: &'a Grid,
    pub walls: &'a Walls,
    pub pours: &'a Pours,
    pub kept: &'a Kept,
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

/// A via of the net, the usual one or the small one.
struct Bore<'a> {
    owner: &'a [Owner],
    others: &'a [u16],
}

pub(super) struct Look<'a> {
    on: &'a Field<'a>,
    window: Window,
    pressure: Option<f32>,
    me: Owner,
    lanes: [Lane<'a>; 2],
    via: Bore<'a>,
    small_via: Option<Bore<'a>>,
    goal: Window,
    /// Whether a layer has none of the goals, so that at least one via is still to come.
    is_off: Vec<bool>,
    /// What a step costs on each layer.
    layers: &'a [f32],
    least: f32,
    via_price: f32,
    /// The least that a turn costs. A change of width hides one.
    turn: f32,
    weight: f32,
    /// How long the necks of the net may be, if that counts.
    longest: Option<Longest>,
}

impl<'a> Look<'a> {
    pub fn new(on: &'a Field<'a>, errand: &Errand) -> Self {
        let own = &errand.line.own;
        let lane = |brush: usize, times: f32| Lane {
            owner: &on.walls.tracks[brush].owner,
            ways: &on.walls.tracks[brush].ways,
            others: on.traffic.on_track(brush),
            times,
        };
        let bore = |brush: usize| Bore {
            owner: &on.walls.vias[brush],
            others: on.traffic.on_via(brush),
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
            lanes: [lane(own.track(false), 1.0), lane(own.track(true), on.prices.narrow)],
            via: bore(own.via),
            small_via: own.small_via.map(bore),
            goal: errand.to.window(on.grid, on.pours),
            is_off,
            layers: on.prices.layers_of(own.net),
            least: on.prices.layers_of(own.net).iter().copied().fold(f32::MAX, f32::min),
            turn: if own.narrow.is_some() {
                on.prices.turn.min(on.prices.change)
            } else {
                on.prices.turn
            },
            longest: Longest::of(errand.line, on.grid),
            weight: own.weight,
            via_price: on.prices.via_of(own, on.grid),
            on,
        }
    }

    /// The least that is still to pay from a place on that was reached like this. The closer it is, the fewer places
    /// a search looks at.
    pub fn left(&self, (layer, x, y): (usize, i32, i32), came: u8) -> f32 {
        let beside = |at: i32, least: i32, most: i32| (least - at).max(at - most).max(0) as f32;
        let across = beside(x, self.goal.left, self.goal.right);
        let down = beside(y, self.goal.top, self.goal.bottom);
        let straight = (across - down).abs() + SQRT_2 * across.min(down);
        // After a via it may go on in any direction.
        let elsewhere = self.via_price + straight * self.least;
        if self.is_off[layer] {
            return elsewhere;
        }
        let turn = if self.is_ahead((x, y), came) { 0.0 } else { self.turn };
        elsewhere.min(straight * self.layers[layer] + turn)
    }

    /// Whether the goals may be reached without a turn.
    fn is_ahead(&self, (x, y): (i32, i32), came: u8) -> bool {
        let goal = &self.goal;
        // How far on it is between two edges, along one axis.
        let within = |at: i32, way: i32, least: i32, most: i32| match way {
            1 => (least - at, most - at),
            -1 => (at - most, at - least),
            _ if (least..=most).contains(&at) => (0, i32::MAX),
            _ => (0, -1),
        };
        let leads = |&(dx, dy): &(i32, i32)| {
            let (across, down) = (
                within(x, dx, goal.left, goal.right),
                within(y, dy, goal.top, goal.bottom),
            );
            across.0.max(down.0).max(0) <= across.1.min(down.1)
        };
        WAYS.get(came as usize).map_or_else(|| WAYS.iter().any(leads), leads)
    }

    fn is_open(&self, owner: Owner) -> bool {
        owner == FREE || owner == self.me
    }

    /// How many times more a place costs with that many others there. `None` when they are walls.
    fn crowd(&self, others: u16) -> Option<f32> {
        match self.pressure {
            Some(pressure) => Some(1.0 + pressure / self.weight * f32::from(others)),
            None => (others == 0).then_some(1.0),
        }
    }

    pub fn start(&self, place: Place, state: u32, memory: &Seeker) -> Option<f32> {
        let lane = &self.lanes[state as usize];
        let n = place as usize;
        if !self.is_open(lane.owner[n]) || !memory.may_be(state, place) {
            return None;
        }
        Some(self.on.traffic.history[n] / self.weight + self.crowd(lane.others[n])? - 1.0)
    }

    pub fn go_on(&self, memory: &mut Seeker, state: u32, at: (usize, i32, i32), cost: f32, has_narrow: bool) {
        let grid = self.on.grid;
        let all = grid.len() as u32;
        let (layer, x, y) = at;
        let place = grid.place(layer, x, y);
        let lane = &self.lanes[state as usize];
        let (came, since) = (memory.came(state * all + place), memory.since(state * all + place));
        let near = memory.near(place);
        let ways = lane.ways[place as usize];
        for (n, (dx, dy)) in WAYS.into_iter().enumerate() {
            let (to_x, to_y) = (x + dx, y + dy);
            if ways & (1 << n) == 0 {
                continue;
            }
            if !self.window.has(to_x, to_y) {
                memory.cut(cost + self.left((layer, to_x, to_y), n as u8));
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
            let along = |longest: Longest| longest.after(since, state == 1, n >= 4, (near, memory.near(to)));
            let Some(since) = self.longest.map_or(Some(since), along) else {
                continue;
            };
            let length = if n < 4 { 1.0 } else { SQRT_2 };
            let turn = if came < 8 {
                self.on.prices.turn * sharp(WAYS[came as usize], (dx, dy))
            } else {
                0.0
            };
            let times = lane.times * self.layers[layer] * self.on.kept.times(to, self.me);
            let price = length * times * (1.0 + self.on.traffic.history[at] / self.weight) * crowd;
            let cost = cost + price + turn;
            memory.reach(
                state * all + to,
                cost,
                (n as u8, since),
                self.left((layer, to_x, to_y), n as u8),
            );
        }
        if has_narrow
            && came != CHANGED
            && let Some(crowd) = self.room_for_track(memory, 1 - state, place)
        {
            let cost = cost + self.on.prices.change * crowd;
            memory.reach(
                (1 - state) * all + place,
                cost,
                (CHANGED, since),
                self.left(at, CHANGED),
            );
        }
        self.change_layer(memory, state, at, cost, has_narrow);
    }

    fn change_layer(
        &self,
        memory: &mut Seeker,
        state: u32,
        (from, x, y): (usize, i32, i32),
        cost: f32,
        has_narrow: bool,
    ) {
        let grid = self.on.grid;
        let (sheet, layers) = (grid.sheet() as u32, grid.layers.len() as u32);
        let (place, spot, from) = (grid.place(from, x, y), grid.place(0, x, y), from as u32);
        if layers < 2 || !memory.may_drill(spot) {
            return;
        }
        let since = memory.since(state * grid.len() as u32 + place);
        let usual = self.room_for(&self.via, spot);
        let small = self.small_via.as_ref().and_then(|via| self.room_for(via, spot));
        if usual.is_none() && small.is_none() {
            return;
        }
        let history: f32 = (0..layers)
            .map(|layer| self.on.traffic.history[(layer * sheet + spot) as usize])
            .sum();
        let prices = self.on.prices;
        let times = 1.0 + history / self.weight / layers as f32;
        let near_pad = if memory.is_near_pad(spot) { prices.near_pad } else { 0.0 };
        for layer in (0..layers).filter(|&layer| layer != from) {
            let to = layer * sheet + spot;
            // The track that goes on from the via has to keep its distance there too, narrow or wide.
            let goes_on = |state: u32| Some((state, self.room_for_track(memory, state, to)?));
            let change = || has_narrow.then(|| goes_on(1 - state)).flatten();
            let Some((to_state, on)) = goes_on(state).or_else(change) else {
                continue;
            };
            let is_change = to_state != state;
            let is_near_pad = has_narrow && (memory.may_be(1, place) || memory.may_be(1, to));
            let vias = [
                (usual, self.via_price, 0),
                (small.filter(|_| is_near_pad), self.via_price + prices.change, SMALL_VIA),
            ];
            for (crowd, price, kind) in vias {
                let Some(crowd) = crowd else { continue };
                let price = price + near_pad + if is_change { prices.change } else { 0.0 };
                let came = FROM_LAYER + from as u8 + kind + if is_change { AND_WIDTH } else { 0 };
                let cost = cost + price * times * crowd.max(on);
                memory.reach(
                    to_state * grid.len() as u32 + to,
                    cost,
                    (came, since),
                    self.left((layer as usize, x, y), came),
                );
            }
        }
    }

    fn room_for(&self, via: &Bore, spot: Place) -> Option<f32> {
        let at = spot as usize;
        self.crowd(via.others[at]).filter(|_| self.is_open(via.owner[at]))
    }

    fn room_for_track(&self, memory: &Seeker, state: u32, place: Place) -> Option<f32> {
        let (lane, at) = (&self.lanes[state as usize], place as usize);
        self.crowd(lane.others[at])
            .filter(|_| self.is_open(lane.owner[at]) && memory.may_be(state, place))
    }
}
