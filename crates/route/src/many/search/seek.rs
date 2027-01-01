//! Finds the cheapest way for a net between two groups of places.
//!
//! The price is the length, more where other nets are and where nets have met before, so that those with another
//! way take it and the one that needs a place keeps it. After L. McMurchie and C. Ebeling, "PathFinder: a
//! negotiation-based performance-driven router for FPGAs", FPGA 1995. How it is carried over to a board, with
//! narrow tracks as a second state of each place, follows Trouting (<https://github.com/TommyHolt/trouting>),
//! Copyright (c) 2026 Tommy Holt, MIT licence.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::many::board::grid::{Grid, Place, WAYS, Window};
use crate::many::board::pours::{Pour, Pours};
use crate::many::nets::task::{Line, Piece};
use crate::many::search::field::Field;
use crate::many::search::look::Look;
use crate::many::search::way::{Step, Way};
use crate::many::widths::chain::{Longest, Near, Necks, Since};

/// Where a way may start or end.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Spots {
    pub places: Vec<Place>,
    /// Filled areas, in which every place will do. A way only ends in them.
    pub pours: Vec<Pour>,
}

impl Spots {
    /// The columns and rows that they are within.
    pub fn window(&self, grid: &Grid, pours: &Pours) -> Window {
        let of_pours = self.pours.iter().filter_map(|&pour| Some(pours.reach(pour)?.1));
        of_pours.fold(grid.round(self.places.iter().copied()), Window::union)
    }

    /// Where they are nearest to a window, and how far that is. Inside the outline of an area any place counts.
    pub fn nearest_to(&self, window: Window, grid: &Grid, pours: &Pours) -> Option<(i32, Window)> {
        let of_places = self.places.iter().map(|&place| grid.round([place]));
        let of_pours = self.pours.iter().filter_map(|&pour| Some(pours.reach(pour)?.1));
        let ends = of_places.chain(of_pours).map(|other| window.nearest_in(other));
        ends.min_by_key(|(away, _)| *away)
    }

    /// Whether there is no copper here that a way could end at, such as an area that got none.
    fn is_nowhere(&self, pours: &Pours) -> bool {
        self.places.is_empty() && self.pours.iter().all(|&pour| pours.reach(pour).is_none())
    }

    pub fn add(&mut self, piece: &Piece) {
        self.places.extend(&piece.starts);
        self.pours.extend(&piece.pours);
    }
}

/// What is looked for.
pub(in crate::many) struct Errand<'a> {
    pub line: &'a Line,
    /// The necks that it has already.
    pub necks: &'a Necks,
    pub from: &'a [Place],
    pub to: &'a Spots,
    pub window: Window,
    /// How much more each other net in the way costs. `None` when others are walls.
    pub pressure: Option<f32>,
    /// Nothing dearer than this is looked for.
    pub most: f32,
    /// How many places are looked at before it gives up.
    pub most_work: u64,
    /// Whether it is worth the time to look for a good way at once, also through others.
    pub is_careful: bool,
    /// Where the net's own vias keep another of its vias away, on the first sheet.
    pub no_vias: &'a [Place],
    /// Where one costs more, as it is near a pad of the net.
    pub near_pads: &'a [Place],
    /// Where it may not go at all.
    pub keep_off: &'a [Place],
}

/// How each place was reached.
const START: u8 = 255;
pub(in crate::many) const CHANGED: u8 = 254;
/// From this on it was through a via, with the layer it came from added, and with what is special about it.
pub(in crate::many) const FROM_LAYER: u8 = 8;
/// The width changed there as well.
pub(in crate::many) const AND_WIDTH: u8 = 64;
/// The via is a small one.
pub(in crate::many) const SMALL_VIA: u8 = 128;

/// How a state was reached last, and for how much.
#[derive(Clone, Copy, Debug, Default)]
struct State {
    cost: f32,
    round: u32,
    since: Since,
    came: u8,
}

/// The memory of a search, used again by the next.
pub(in crate::many) struct Seeker {
    /// What is known of each state. One that no search of this round came to is as good as empty.
    states: Vec<State>,
    round: u32,
    /// The most that a way may cost.
    most: f32,
    goals: Vec<u32>,
    /// Where the track may be narrow: the round, and what is there in the lowest two bits.
    narrow: Vec<u32>,
    /// Whether it may be so anywhere.
    is_narrow_anywhere: bool,
    no_vias: Vec<u32>,
    near_pads: Vec<u32>,
    /// Which ways on are straight at the pads of the net: the round, and one bit for each in the lowest eight.
    leaving: Vec<u32>,
    /// Empty until something is to be kept off.
    keep_off: Vec<u32>,
    /// The least that a way past the window of the last search would cost. What costs less isn't found in a larger one.
    past: f32,
    /// Whether the last search gave up before it had looked everywhere.
    pub has_given_up: bool,
    /// By rank, the lowest first.
    open: BinaryHeap<Reverse<u64>>,
    /// How many places were looked at in all, which is the same on every machine.
    pub work: u64,
}

/// More than there are states, so that the lowest digits of a rank hold one.
const AT: u64 = 1 << 27;

/// What comes first: the state on the way that can be cheapest, and of equals the one with the least still to go.
fn rank(cost: f32, left: f32, at: u32) -> u64 {
    // Eighths of a step tell ways apart well enough. Conversions stop at the largest number.
    let whole = u64::from(((cost + left) * 8.0) as u32).min((1 << 27) - 1);
    let left = u64::from(left as u32).min(1023);
    ((whole << 10) | left) * AT + u64::from(at)
}

impl Seeker {
    pub fn new(grid: &Grid, has_narrow: bool) -> Self {
        let states = grid.len() * if has_narrow { 2 } else { 1 };
        Self {
            states: vec![State::default(); states],
            round: 0,
            most: 0.0,
            goals: vec![0; grid.len()],
            narrow: vec![0; if has_narrow { grid.len() } else { 0 }],
            is_narrow_anywhere: false,
            no_vias: vec![0; grid.sheet()],
            near_pads: vec![0; grid.sheet()],
            leaving: vec![0; grid.len()],
            keep_off: Vec::new(),
            past: f32::MAX,
            has_given_up: false,
            open: BinaryHeap::new(),
            work: 0,
        }
    }

    /// How many bytes one takes, but for what it is kept off.
    pub fn memory(grid: &Grid, has_narrow: bool) -> usize {
        let (states, narrow) = if has_narrow { (2, 4) } else { (1, 0) };
        grid.len() * (states * size_of::<State>() + 8 + narrow) + grid.sheet() * 8
    }

    /// The cheapest way, from a place of `from` to one of `to`.
    pub fn find(&mut self, on: &Field, errand: &Errand) -> Option<Way> {
        self.round += 1;
        self.open.clear();
        self.most = errand.most;
        self.past = f32::MAX;
        self.has_given_up = false;
        if errand.to.is_nowhere(on.pours) {
            return None;
        }
        let most_work = self.work.saturating_add(errand.most_work);
        let round = self.round;
        errand
            .to
            .places
            .iter()
            .for_each(|&place| self.goals[place as usize] = round);
        errand
            .no_vias
            .iter()
            .for_each(|&place| self.no_vias[place as usize] = round);
        errand
            .near_pads
            .iter()
            .for_each(|&place| self.near_pads[place as usize] = round);
        if !errand.keep_off.is_empty() {
            self.keep_off.resize(on.grid.len(), 0);
        }
        errand
            .keep_off
            .iter()
            .for_each(|&place| self.keep_off[place as usize] = round);
        let line = errand.line;
        line.leaving
            .iter()
            .for_each(|&(place, ways)| self.leaving[place as usize] = round << 8 | u32::from(ways));
        self.is_narrow_anywhere = line.own.is_narrow_anywhere();
        let has_narrow = self.is_narrow_anywhere || line.own.narrow.is_some() && !line.narrow.is_empty();
        if has_narrow {
            line.narrow
                .iter()
                .for_each(|nearby| self.narrow[nearby.place as usize] = round << 2 | nearby.near as u32);
        }
        let look = Look::new(on, errand).with_guide(errand);
        self.work += look.guide.as_ref().map_or(0, |guide| guide.work);
        let longest = Longest::of(line, on.grid);
        let already = |place: Place| longest.map_or(0, |_| errand.necks.at(line, place));
        let all = on.grid.len() as u32;
        for &place in errand.from {
            let spot = on.grid.split(place);
            if !errand.window.has(spot.1, spot.2) {
                self.cut(look.left(spot, START));
                continue;
            }
            let since = Since {
                narrow: already(place),
                wide: 0,
            };
            for state in u32::from(look.stays_narrow)..=u32::from(has_narrow) {
                if let Some(price) = look.start(place, state, self) {
                    self.reach(state * all + place, price, (START, since), look.lefts(spot, START));
                }
            }
        }
        while let Some(Reverse(next)) = self.open.pop() {
            let at = (next & (AT - 1)) as u32;
            let place = at % all;
            let spot = on.grid.split(place);
            let State { cost, came, .. } = self.states[at as usize];
            // It was reached for less since it was put there.
            if next > rank(cost, look.lefts(spot, came).1, at) {
                continue;
            }
            let pour = on.pours.at(place);
            let is_short = |longest: Longest| {
                let since = self.states[at as usize].since.narrow;
                since == 0 || since.saturating_add(already(place)) <= longest.most
            };
            let is_goal = self.goals[place as usize] == round && longest.is_none_or(is_short);
            if is_goal || pour != 0 && errand.to.pours.contains(&pour) {
                return Some(self.way_to(on.grid, at));
            }
            if self.work >= most_work {
                self.has_given_up = true;
                return None;
            }
            self.work += 1;
            look.go_on(self, at / all, spot, cost, has_narrow);
        }
        None
    }

    /// Notes that a place outside the window was left out, from which a way would cost so much at least.
    pub fn cut(&mut self, least: f32) {
        self.past = self.past.min(least);
    }

    /// Whether the last search would have gone on past its window. If not, a larger one finds nothing more.
    pub fn is_cut(&self) -> bool {
        self.past <= self.most
    }

    /// Notes that a state can be reached for so much, unless it was for less.
    pub fn reach(&mut self, at: u32, cost: f32, (came, since): (u8, Since), (left, guess): (f32, f32)) {
        let state = &mut self.states[at as usize];
        if cost + left > self.most || state.round == self.round && state.cost <= cost {
            return;
        }
        let round = self.round;
        *state = State {
            cost,
            round,
            since,
            came,
        };
        self.open.push(Reverse(rank(cost, guess, at)));
    }

    /// Whether the track may be there with that width: narrow only near its own pads, unless it may be so anywhere.
    pub fn may_be(&self, state: u32, place: Place) -> bool {
        let is_kept_off = self.keep_off.get(place as usize) == Some(&self.round);
        let is_wide_enough = || self.is_narrow_anywhere || self.narrow[place as usize] >> 2 == self.round;
        !is_kept_off && (state == 0 || is_wide_enough())
    }

    /// What of the net is at a place.
    pub fn near(&self, place: Place) -> Near {
        let mark = self.narrow.get(place as usize).copied().unwrap_or(0);
        match mark & 3 {
            _ if mark >> 2 != self.round => Near::Board,
            mark if mark == Near::End as u32 => Near::End,
            mark if mark == Near::Pad as u32 => Near::Pad,
            _ => Near::Board,
        }
    }

    /// How far a state has come along a neck.
    pub fn since(&self, at: u32) -> Since {
        self.states[at as usize].since
    }

    /// Whether the net's own vias leave room for another there.
    pub fn may_drill(&self, spot: Place) -> bool {
        self.no_vias[spot as usize] != self.round
    }

    /// Whether a via there is near a pad of the net.
    pub fn is_near_pad(&self, spot: Place) -> bool {
        self.near_pads[spot as usize] == self.round
    }

    /// Whether a step to a place is at a pad of the net, and not straight out of it or into it.
    pub fn is_askew(&self, to: Place, way: usize) -> bool {
        let mark = self.leaving[to as usize];
        mark >> 8 == self.round && mark & (1 << way) == 0
    }

    /// Whether the last search came to a place, wide or narrow.
    pub fn was_reached(&self, grid: &Grid, place: Place) -> bool {
        let states = (place as usize..self.states.len()).step_by(grid.len());
        states.into_iter().any(|at| self.states[at].round == self.round)
    }

    /// How a state was reached.
    pub fn came(&self, at: u32) -> u8 {
        self.states[at as usize].came
    }

    fn way_to(&self, grid: &Grid, end: u32) -> Way {
        let all = grid.len() as u32;
        let states = std::iter::successors(Some(end), |&at| self.before(grid, at));
        let mut steps: Vec<Step> = states.map(|at| self.step(at, all)).collect();
        steps.reverse();
        Way(steps)
    }

    fn step(&self, at: u32, all: u32) -> Step {
        let step = Step::new(at % all, at >= all);
        let came = self.came(at);
        let is_small = came < CHANGED && came & SMALL_VIA != 0;
        if is_small { step.through_small() } else { step }
    }

    /// Where a state was reached from.
    fn before(&self, grid: &Grid, at: u32) -> Option<u32> {
        let (all, sheet) = (grid.len() as u32, grid.sheet() as u32);
        match self.came(at) {
            START => None,
            CHANGED => Some((at + all) % (2 * all)),
            via if via >= FROM_LAYER => {
                let layer = u32::from((via & !(SMALL_VIA | AND_WIDTH)) - FROM_LAYER);
                let state = (at / all) ^ u32::from(via & AND_WIDTH != 0);
                Some(state * all + layer * sheet + at % all % sheet)
            }
            way => {
                let (dx, dy) = WAYS[way as usize];
                Some((at as i64 - i64::from(dy) * i64::from(grid.width) - i64::from(dx)) as u32)
            }
        }
    }
}
