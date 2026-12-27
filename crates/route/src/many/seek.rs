//! Finds the cheapest way for a net between two groups of places.
//!
//! The price is the length, more where other nets are and where nets have met before, so that those with another
//! way take it and the one that needs a place keeps it. After L. McMurchie and C. Ebeling, "PathFinder: a
//! negotiation-based performance-driven router for FPGAs", FPGA 1995. How it is carried over to a board, with
//! narrow tracks as a second state of each place, follows Trouting (<https://github.com/TommyHolt/trouting>),
//! Copyright (c) 2026 Tommy Holt, MIT licence.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::brushes::Own;
use super::grid::{Grid, Place, WAYS, Window};
use super::look::{Field, Look};
use super::pours::{Pour, Pours};
use super::task::Piece;
use super::way::{Step, Way};

/// Where a way may start or end.
#[derive(Clone, Debug, Default)]
pub(super) struct Spots {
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

    pub fn add(&mut self, piece: &Piece) {
        self.places.extend(&piece.places);
        self.pours.extend(&piece.pours);
    }
}

/// What is looked for.
pub(super) struct Errand<'a> {
    pub own: &'a Own,
    pub from: &'a [Place],
    pub to: &'a Spots,
    pub window: Window,
    /// How much more each other net in the way costs. `None` when others are walls.
    pub pressure: Option<f32>,
    /// Nothing dearer than this is looked for.
    pub most: f32,
    /// Where the track may be narrow.
    pub narrow: &'a [Place],
    /// Where the net's own vias keep another of its vias away, on the first sheet.
    pub no_vias: &'a [Place],
}

/// How each place was reached.
const START: u8 = 255;
pub(super) const CHANGED: u8 = 254;
pub(super) const FROM_LAYER: u8 = 8;

/// The memory of a search, used again by the next.
pub(super) struct Seeker {
    cost: Vec<f32>,
    seen: Vec<u32>,
    came: Vec<u8>,
    round: u32,
    /// The most that a way may cost.
    most: f32,
    goals: Vec<u32>,
    narrow: Vec<u32>,
    no_vias: Vec<u32>,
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
            cost: vec![0.0; states],
            seen: vec![0; states],
            came: vec![0; states],
            round: 0,
            most: 0.0,
            goals: vec![0; grid.len()],
            narrow: vec![0; if has_narrow { grid.len() } else { 0 }],
            no_vias: vec![0; grid.sheet()],
            open: BinaryHeap::new(),
            work: 0,
        }
    }

    /// The cheapest way, from a place of `from` to one of `to`.
    pub fn find(&mut self, on: &Field, errand: &Errand) -> Option<Way> {
        self.round += 1;
        self.open.clear();
        self.most = errand.most;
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
        let has_narrow = errand.own.narrow.is_some() && !errand.narrow.is_empty();
        if has_narrow {
            errand
                .narrow
                .iter()
                .for_each(|&place| self.narrow[place as usize] = round);
        }
        let look = Look::new(on, errand);
        let all = on.grid.len() as u32;
        for &place in errand.from {
            for state in 0..=u32::from(has_narrow) {
                if let Some(price) = look.start(place, state, self) {
                    self.reach(state * all + place, price, START, look.left(place));
                }
            }
        }
        while let Some(Reverse(next)) = self.open.pop() {
            let at = (next & (AT - 1)) as u32;
            let place = at % all;
            let cost = self.cost[at as usize];
            // It was reached for less since it was put there.
            if next > rank(cost, look.left(place), at) {
                continue;
            }
            let pour = on.pours.at(place);
            if self.goals[place as usize] == round || pour != 0 && errand.to.pours.contains(&pour) {
                return Some(self.way_to(on.grid, at));
            }
            self.work += 1;
            look.go_on(self, at / all, place, cost, has_narrow);
        }
        None
    }

    /// Notes that a state can be reached for so much, unless it was for less.
    pub fn reach(&mut self, at: u32, cost: f32, came: u8, left: f32) {
        let n = at as usize;
        if cost + left > self.most || self.seen[n] == self.round && self.cost[n] <= cost {
            return;
        }
        (self.seen[n], self.cost[n], self.came[n]) = (self.round, cost, came);
        self.open.push(Reverse(rank(cost, left, at)));
    }

    /// Whether the track may have that width there: narrow only near its own pads.
    pub fn may_be(&self, state: u32, place: Place) -> bool {
        state == 0 || self.narrow[place as usize] == self.round
    }

    /// Whether the net's own vias leave room for another there.
    pub fn may_drill(&self, spot: Place) -> bool {
        self.no_vias[spot as usize] != self.round
    }

    /// How a state was reached.
    pub fn came(&self, at: u32) -> u8 {
        self.came[at as usize]
    }

    fn way_to(&self, grid: &Grid, end: u32) -> Way {
        let all = grid.len() as u32;
        let states = std::iter::successors(Some(end), |&at| self.before(grid, at));
        let mut steps: Vec<Step> = states.map(|at| Step::new(at % all, at >= all)).collect();
        steps.reverse();
        Way(steps)
    }

    /// Where a state was reached from.
    fn before(&self, grid: &Grid, at: u32) -> Option<u32> {
        let (all, sheet) = (grid.len() as u32, grid.sheet() as u32);
        match self.came[at as usize] {
            START => None,
            CHANGED => Some((at + all) % (2 * all)),
            layer if layer >= FROM_LAYER => {
                let (state, spot) = (at / all, at % all % sheet);
                Some(state * all + u32::from(layer - FROM_LAYER) * sheet + spot)
            }
            way => {
                let (dx, dy) = WAYS[way as usize];
                Some((at as i64 - i64::from(dy) * i64::from(grid.width) - i64::from(dx)) as u32)
            }
        }
    }
}
