//! Where a search may go on from a place, and for how much.

use crate::many::bargain::gather::Pitch;
use crate::many::board::grid::{Place, WAYS, Window};
use crate::many::board::pours::Pour;
use crate::many::board::walls::{FREE, Owner, owner};
use crate::many::search::field::Field;
use crate::many::search::guide::{CoarseGrid, Guide, SIDE, Toll};
use crate::many::search::lanes::{Bore, Lane, Others};
use crate::many::search::prices::sharp;
use crate::many::search::seek::{AND_WIDTH, CHANGED, Errand, FROM_LAYER, SMALL_VIA, Seeker};
use crate::many::widths::chain::Longest;

/// While nets still bargain for places, any good way will do, as it is laid again anyway. So what is still to go counts
/// this many times, and the search runs straight for the goal. In the end each way is made as short as can be.
const HASTE: f32 = 1.6;
/// The same with a guide, which already knows the way. A step across and one down cost nearly as much as a slanted one, so
/// without any haste all ways through a box come to the same, and the search looks at the whole of it.
const HASTE_WITH_GUIDE: f32 = 1.1;
/// The same for the run of a supply through the whole board, which has a guide. Without any haste it takes longer than all
/// else on a large board, and is no better.
const HASTE_OF_RUN: f32 = 1.3;
/// A way at least this long, in places, is worth a guide.
const FAR: i32 = 40;
/// What a step costs in the guide where there is no way. Some squares only look shut, as a track may bend in them.
const WALL: f32 = 20.0;
/// Where a step across and one down are in [`WAYS`].
const ACROSS: usize = 0;
const DOWN: usize = 2;

pub(in crate::many) struct Look<'a> {
    on: &'a Field<'a>,
    window: Window,
    pressure: Option<f32>,
    me: Owner,
    lanes: [Lane<'a>; 2],
    /// How far away the next track of a bundle is, for the wide track and the narrow one.
    pitches: [&'a Pitch; 2],
    /// The same for the next via of a row.
    /// None if it goes down into areas of its own.
    row: Option<(i32, i32)>,
    via: Bore<'a>,
    small_via: Option<Bore<'a>>,
    goal: Window,
    /// Whether a layer has none of the goals, so that at least one via is still to come.
    is_off: Vec<bool>,
    /// Whether the net has only its narrower track.
    pub stays_narrow: bool,
    /// What a step costs on each layer.
    layers: &'a [f32],
    /// What a slanted step costs.
    slant: f32,
    least: f32,
    via_price: f32,
    /// The least that a turn costs. A change of width hides one.
    turn: f32,
    weight: f32,
    /// How long the necks of the net may be, if that counts.
    longest: Option<Longest>,
    /// What says about how much is still to pay, for a long way through others.
    pub guide: Option<Guide<'a>>,
    /// How many times what is still to pay counts in what comes first.
    haste: f32,
}

impl<'a> Look<'a> {
    pub fn new(on: &'a Field<'a>, errand: &Errand) -> Self {
        let own = &errand.line.own;
        let marks = |n: usize| on.own.map(|own| (&own.on[n][..], own.round));
        let lane = |brush: usize, times: f32, n: usize| Lane {
            owner: &on.walls.tracks[brush].owner,
            ways: &on.walls.tracks[brush].ways,
            others: Others {
                all: on.traffic.on_track(brush),
                own: marks(n),
            },
            times,
        };
        let bore = |brush: usize, n: usize| Bore {
            owner: &on.walls.vias[brush],
            others: Others {
                all: on.traffic.on_via(brush),
                own: marks(n),
            },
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
                lane(own.track(false), 1.0, 0),
                lane(own.track(true), on.prices.narrow_of(own), 1),
            ],
            pitches: [false, true].map(|is_narrow| &on.pitches[own.track(is_narrow)]),
            row: (!errand.line.has_area()).then(|| on.rows[own.via]),
            via: bore(own.via, 2),
            small_via: own.small_via.map(|via| bore(via, 3)),
            goal: errand.to.window(on.grid, on.pours),
            is_off,
            stays_narrow: on.prices.stays_narrow(own),
            layers: on.prices.layers_of(own.net),
            slant: on.prices.length(own.net, (1, 1)),
            least: on.prices.layers_of(own.net).iter().copied().fold(f32::MAX, f32::min),
            turn: if own.narrow.is_some() {
                on.prices.turn.min(on.prices.change)
            } else {
                on.prices.turn
            },
            longest: Longest::of(errand.line, on.grid),
            weight: own.weight,
            via_price: on.prices.via,
            guide: None,
            haste: errand.pressure.map_or(1.0, |_| HASTE),
            on,
        }
    }

    /// With a guide, if the way is long and leads through others.
    pub fn with_guide(mut self, errand: &Errand) -> Self {
        let start = self.on.grid.round(errand.from.iter().copied());
        let end = errand.to.nearest_to(start, self.on.grid, self.on.pours);
        let is_far = end.is_some_and(|(away, _)| away >= FAR);
        if self.pressure.is_some() && (errand.is_careful || is_far) {
            let squares = CoarseGrid::new(self.on.grid, self.window);
            let toll = |layer: usize, square: Window| self.toll(layer, square);
            let via = |square: Window| self.via_toll(square);
            let mut to = errand.to.places.clone();
            errand.to.pours.iter().for_each(|&pour| to.extend(self.some_of(pour)));
            self.guide = Some(Guide::new(squares, errand.from, &to, toll, via));
            self.haste = if errand.is_careful {
                HASTE_OF_RUN
            } else {
                HASTE_WITH_GUIDE
            };
        }
        self
    }

    /// Some places of a filled area, close enough for one in each square of a guide that it covers.
    fn some_of(&self, pour: Pour) -> impl Iterator<Item = Place> + '_ {
        let (grid, step) = (self.on.grid, SIDE as usize / 2);
        let reach = self.on.pours.reach(pour).into_iter();
        let all = reach.flat_map(move |(layer, window)| {
            let rows = (window.top..=window.bottom).step_by(step);
            rows.flat_map(move |y| {
                (window.left..=window.right)
                    .step_by(step)
                    .map(move |x| grid.place(layer, x, y))
            })
        });
        all.filter(move |&place| self.on.pours.at(place) == pour)
    }

    /// What it costs to go through a square: along the best of its rows and of its columns.
    fn toll(&self, layer: usize, square: Window) -> Toll {
        let (grid, lane) = (self.on.grid, &self.lanes[usize::from(self.stays_narrow)]);
        let mut rows = [0.0_f32; SIDE as usize];
        let mut columns = [0.0_f32; SIDE as usize];
        let state = u32::from(self.stays_narrow);
        for (row, y) in rows.iter_mut().zip(square.top..=square.bottom) {
            for (column, x) in columns.iter_mut().zip(square.left..=square.right) {
                let at = grid.place(layer, x, y) as usize;
                let crowd = self.crowd(lane.others.at(at)).filter(|_| self.is_open(lane.owner[at]));
                let met_before = 1.0 + self.on.traffic.history[at] / self.weight;
                let place = grid.place(layer, x, y);
                let times = self.layers[layer] * self.on.kept.times(place, self.me);
                let price = crowd.map_or(WALL, |crowd| times * met_before * crowd);
                *row += price * self.beside(state, place, ACROSS);
                *column += price * self.beside(state, place, DOWN);
            }
        }
        let (across, down) = (square.right - square.left + 1, square.bottom - square.top + 1);
        let least = |all: &[f32], count: i32| all[..count as usize].iter().copied().fold(f32::MAX, f32::min);
        Toll {
            across: least(&rows, down) / across as f32,
            down: least(&columns, across) / down as f32,
        }
    }

    /// What the cheapest via in a square costs.
    fn via_toll(&self, square: Window) -> f32 {
        let spots = (square.top..=square.bottom).flat_map(|y| (square.left..=square.right).map(move |x| (x, y)));
        let crowds = spots.filter_map(|(x, y)| self.room_for(&self.via, self.on.grid.place(0, x, y)));
        crowds.fold(f32::MAX, |least, crowd| least.min(crowd * self.via_price))
    }

    /// The least that is still to pay, and what is guessed for it to say what comes first.
    pub fn lefts(&self, at: (usize, i32, i32), came: u8) -> (f32, f32) {
        let least = self.left(at, came);
        let guess = self.guide.as_ref().map_or(least, |guide| guide.left(at).max(least));
        (least, guess * self.haste)
    }

    /// The least that is still to pay from a place on that was reached like this. The closer it is, the fewer places
    /// a search looks at.
    pub fn left(&self, (layer, x, y): (usize, i32, i32), came: u8) -> f32 {
        let beside = |at: i32, least: i32, most: i32| (least - at).max(at - most).max(0) as f32;
        let across = beside(x, self.goal.left, self.goal.right);
        let down = beside(y, self.goal.top, self.goal.bottom);
        let straight = (across - down).abs() + self.on.prices.slant.min(2.0) * across.min(down);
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

    /// How many times more a step costs that has no track beside it, while bundles are made.
    fn beside(&self, state: u32, to: Place, way: usize) -> f32 {
        let bundles = &self.on.traffic.bundles;
        match bundles.is_empty() {
            true => 1.0,
            false => bundles.times(self.on.grid, self.me, self.pitches[state as usize], to, way),
        }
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
        Some(self.on.traffic.history[n] / self.weight + self.crowd(lane.others.at(n))? - 1.0)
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
            let Some(crowd) = self.crowd(lane.others.at(at)) else {
                continue;
            };
            let along = |longest: Longest| longest.after(since, state == 1, n >= 4, (near, memory.near(to)));
            let Some(since) = self.longest.map_or(Some(since), along) else {
                continue;
            };
            let length = if n >= 4 { self.slant } else { 1.0 };
            let turn = if came < 8 {
                self.on.prices.turn * sharp(WAYS[came as usize], (dx, dy))
            } else {
                0.0
            };
            let times = lane.times
                * self.layers[layer]
                * self.on.kept.times(to, self.me)
                * if memory.is_askew(to, n) {
                    self.on.prices.askew
                } else {
                    1.0
                }
                * self.beside(state, to, n);
            let price = length * times * (1.0 + self.on.traffic.history[at] / self.weight) * crowd;
            let cost = cost + price + turn;
            memory.reach(
                state * all + to,
                cost,
                (n as u8, since),
                self.lefts((layer, to_x, to_y), n as u8),
            );
        }
        if has_narrow
            && !self.stays_narrow
            && came != CHANGED
            && let Some(crowd) = self.room_for_track(memory, 1 - state, place)
        {
            let cost = cost + self.on.prices.change * crowd;
            memory.reach(
                (1 - state) * all + place,
                cost,
                (CHANGED, since),
                self.lefts(at, CHANGED),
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
        let bundles = Some(&self.on.traffic.bundles).filter(|bundles| !bundles.is_empty());
        let stray = match bundles.zip(self.row) {
            Some((bundles, row)) => bundles.via_times(grid, self.me, row, spot) - 1.0,
            None => 0.0,
        };
        let stray = match self.row {
            Some(_) => stray + self.on.via_lines.times(spot) - 1.0,
            None => stray,
        };
        let near_pad = if memory.is_near_pad(spot) { prices.near_pad } else { 0.0 };
        for layer in (0..layers).filter(|&layer| layer != from) {
            let to = layer * sheet + spot;
            // The track that goes on from the via has to keep its distance there too, narrow or wide.
            let goes_on = |state: u32| Some((state, self.room_for_track(memory, state, to)?));
            let change = || (has_narrow && !self.stays_narrow).then(|| goes_on(1 - state)).flatten();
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
                let price = price + stray * self.via_price + near_pad + if is_change { prices.change } else { 0.0 };
                let came = FROM_LAYER + from as u8 + kind + if is_change { AND_WIDTH } else { 0 };
                let cost = cost + price * times * crowd.max(on);
                memory.reach(
                    to_state * grid.len() as u32 + to,
                    cost,
                    (came, since),
                    self.lefts((layer as usize, x, y), came),
                );
            }
        }
    }

    fn room_for(&self, via: &Bore, spot: Place) -> Option<f32> {
        let at = spot as usize;
        self.crowd(via.others.at(at)).filter(|_| self.is_open(via.owner[at]))
    }

    fn room_for_track(&self, memory: &Seeker, state: u32, place: Place) -> Option<f32> {
        let (lane, at) = (&self.lanes[state as usize], place as usize);
        self.crowd(lane.others.at(at))
            .filter(|_| self.is_open(lane.owner[at]) && memory.may_be(state, place))
    }
}
