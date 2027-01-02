//! Lays all nets again and again until none is in the way of another.
//!
//! In the first round each net goes the cheapest way as if it had the board nearly to itself. In every next one the
//! nets that meet others are laid again, and being where another net is costs more each time. The shape of the
//! rounds follows Trouting (<https://github.com/TommyHolt/trouting>), Copyright (c) 2026 Tommy Holt, MIT licence.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::time::Instant;

use ecad_model::Nm;

use crate::many::bargain::gather::Bundles;
use crate::many::bargain::known::Known;
use crate::many::board::grid::Place;
use crate::many::board::ground::Ground;
use crate::many::board::reach::Marks;
use crate::many::board::spacing::{Spacing, Stays};
use crate::many::board::traffic::Traffic;
use crate::many::board::walls::owner;
use crate::many::lay::showing::Showing;
use crate::many::search::join::{Limits, Search};
use crate::many::search::prices::Prices;
use crate::many::search::seek::Seeker;
use crate::many::search::way::Way;
use crate::many::{Progress, Watch};

/// One go at all nets, with prices of its own.
pub(in crate::many) struct Try<'a> {
    pub ground: &'a Ground,
    pub prices: Prices,
    pub traffic: Traffic,
    pub seeker: Seeker,
    /// How many may look at the same time, and the memories of all but the first.
    pub at_once: usize,
    pub(in crate::many) others: Vec<(Seeker, Marks)>,
    pub(in crate::many) marks: Marks,
    pub nets: Vec<Net>,
    /// Round the places of its own vias, for each via brush.
    pub beside: Vec<Vec<(i32, i32)>>,
    /// Who is shown the nets while they are laid, if anyone.
    pub showing: Option<Showing<'a>>,
    pub most: Most,
    /// Nets that are not laid again.
    pub stays: BTreeSet<usize>,
}

/// How much a go may do. Then what it has is brought in order, and that counts.
#[derive(Clone, Copy)]
pub(in crate::many) struct Most {
    /// How many places it may look at.
    pub work: u64,
    pub until: Option<Instant>,
}

impl Most {
    pub const ANY: Self = Self {
        work: u64::MAX,
        until: None,
    };
}

/// Whether the time is up.
pub(in crate::many) fn is_over(until: Option<Instant>) -> bool {
    until.is_some_and(|until| Instant::now() >= until)
}

/// How far a net has come.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Net {
    pub ways: Vec<Way>,
    /// The pieces that nothing joins to the first, by their places in its [`Line`].
    pub open: Vec<usize>,
    /// Whether it had no way past its protection at any price, and goes the shortest way instead.
    pub passes_in_vain: bool,
}

/// What being where another net is costs at first, how many times more each round, and at most.
/// Raised slowly, as a net that is pushed hard goes far out of its way before the others had time to make room.
const PRESSURE: (f32, f32, f32) = (0.5, 1.3, 50.0);
/// This part of its work and its time a go may spend on the rounds. The rest is for what they leave open.
const FOR_ROUNDS: f64 = 0.8;
/// It is at its most after this part of the rounds that a large board has work for, so that they come to an end.
const RISES: f64 = 0.7;
/// What a place costs more after each round in which nets met there.
const HISTORY: f32 = 0.3;
const MOST_ROUNDS: usize = 150;
/// After so many rounds without a clearly calmer one there will hardly be one.
const PATIENCE: usize = 15;
/// How much calmer is clearly calmer.
const CALMER: f64 = 0.8;
/// Nets this near to where others meet are laid again as well.
const NEIGHBOUR: Nm = 1_500_000;

impl<'a> Try<'a> {
    pub fn new(ground: &'a Ground, prices: Prices, most: Most) -> Self {
        let grid = &ground.grid;
        let has_narrow = ground.lines.iter().any(|line| line.own.narrow.is_some());
        let mut spacing = Spacing::default();
        let beside = ground.brushes.vias.iter().map(|via| {
            let squares = spacing.squares(via.beside, grid.step, Stays::Yes, Stays::Yes);
            let most = f64::from(squares).sqrt().ceil() as i32;
            let all = (-most..=most).flat_map(|y| (-most..=most).map(move |x| (x, y)));
            all.filter(|(x, y)| x * x + y * y < squares).collect()
        });
        let mut traffic = Traffic::new(grid.clone(), ground.reaches.clone());
        if !ground.groups.is_empty() {
            traffic.bundles = Bundles::new(grid, Some(ground.groups.clone()));
        }
        Self {
            traffic,
            seeker: Seeker::new(grid, has_narrow),
            at_once: 1,
            others: Vec::new(),
            marks: Marks::default(),
            nets: vec![Net::default(); ground.lines.len()],
            beside: beside.collect(),
            prices,
            ground,
            showing: None,
            most,
            stays: BTreeSet::new(),
        }
    }

    pub fn work(&self) -> u64 {
        self.seeker.work + self.others.iter().map(|(seeker, _)| seeker.work).sum::<u64>()
    }

    pub fn show(&self) {
        if let Some(showing) = &self.showing {
            showing.show(self.ground, &self.nets);
        }
    }

    /// Whether it has done as much as it may. What it has then is what counts.
    pub fn is_spent(&self) -> bool {
        self.work() >= self.most.work || is_over(self.most.until)
    }

    /// The first round: each net as if it had the board nearly to itself, but for those with ways that are known.
    /// `false` when it was stopped or the time was up.
    pub fn start(&mut self, known: &Known, watch: &Watch) -> bool {
        for n in 0..self.nets.len() {
            if let Some(ways) = known.of(self.ground, n).cloned() {
                self.set(n, Net { ways, ..Net::default() });
            }
        }
        for n in self.order() {
            if known.of(self.ground, n).is_some() {
                continue;
            }
            if watch.is_stopped() || is_over(self.most.until) {
                return false;
            }
            // Beside what is known as long as there is a way, as that has been made short already.
            let is_beside = !known.is_empty() && !known.is_rough && {
                self.lay_again(n, None);
                self.nets[n].open.is_empty()
            };
            if !is_beside {
                self.lay_again(n, Some(PRESSURE.0));
            }
            self.show();
        }
        true
    }

    /// The nets that ask to be first, then those of each group one beside the other, and then the shortest.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.nets.len()).collect();
        order.sort_by_key(|&n| {
            let line = &self.ground.lines[n];
            let place = self.ground.groups.place(owner(line.own.net));
            (Reverse(line.priority), place.is_none(), place, line.spread, n)
        });
        order
    }

    /// Goes on from the first round until no net is in the way of another, it stops getting better or it has looked at
    /// enough. `false` when it was stopped, also by having looked at more than `most_work`.
    pub fn run(&mut self, watch: &Watch, most_work: &dyn Fn() -> u64) -> bool {
        let all = self.most;
        if all.work < u64::MAX {
            self.most.work = (all.work as f64 * FOR_ROUNDS) as u64;
        }
        let now = Instant::now();
        let in_time = |until: Instant| now + until.saturating_duration_since(now).mul_f64(FOR_ROUNDS);
        self.most.until = all.until.map(in_time);
        let is_done = self.go_round(watch, most_work);
        self.most = all;
        is_done
    }

    fn go_round(&mut self, watch: &Watch, most_work: &dyn Fn() -> u64) -> bool {
        let order = self.order();
        // What was left out of a line may have been all that its ways were laid for.
        let is_bare = |n: &usize| self.nets[*n].ways.is_empty() && self.ground.lines[*n].pieces.len() > 1;
        let mut todo: Vec<usize> = order.iter().copied().filter(is_bare).collect();
        let mut pressure = PRESSURE.0;
        let mut calmest: Option<(usize, Vec<Net>)> = None;
        let mut waits = (usize::MAX, 0);
        for round in 0..MOST_ROUNDS {
            if !self.lay_clashes_again(std::mem::take(&mut todo), pressure, watch, most_work) {
                return false;
            }
            let met: Vec<(usize, Vec<Place>)> = self.meetings();
            watch.tell(Progress::Meeting(met.len()));
            let count: usize = met.iter().map(|(_, places)| places.len()).sum();
            if calmest.as_ref().is_none_or(|(least, _)| count < *least) {
                calmest = Some((count, self.nets.clone()));
            }
            if count == 0 {
                return true;
            }
            if (count as f64) < waits.0 as f64 * CALMER {
                waits = (count, round);
            } else if round - waits.1 >= PATIENCE || self.is_spent() {
                break;
            }
            for place in met.iter().flat_map(|(_, places)| places) {
                self.traffic.history[*place as usize] += HISTORY;
            }
            pressure = (pressure * self.rise(pressure, round)).min(PRESSURE.2);
            let near = self.nets_near(met.iter().flat_map(|(_, places)| places.iter().copied()));
            let again: BTreeSet<usize> = met.iter().map(|(n, _)| *n).chain(near).collect();
            todo.clear();
            todo.extend(order.iter().copied().filter(|n| again.contains(n)));
        }
        if let Some((_, nets)) = calmest {
            self.go_back_to(nets);
        }
        true
    }

    /// How many times more it costs in the next round to be where another net is, after so many rounds. On a large board
    /// there are few, and at the usual pace they would end long before the nets give way to each other.
    fn rise(&self, pressure: f32, rounds: usize) -> f32 {
        let each = self.work() as f64 / rounds.max(1) as f64;
        let left = self.most.work.saturating_sub(self.work()) as f64 / each.max(1.0);
        let needed = f64::from(PRESSURE.2 / pressure).powf(1.0 / (left * RISES).max(1.0));
        (needed as f32).max(PRESSURE.1)
    }

    /// Puts all nets as they were at some time before.
    pub fn go_back_to(&mut self, nets: Vec<Net>) {
        for (n, net) in nets.into_iter().enumerate() {
            if self.nets[n].ways != net.ways {
                self.set(n, net);
            } else {
                self.nets[n] = net;
            }
        }
    }

    /// Takes a net off the grid and puts it there in another way.
    pub fn set(&mut self, n: usize, net: Net) {
        let own = &self.ground.lines[n].own;
        self.traffic.change(own, &self.nets[n].ways, &net.ways);
        self.nets[n] = net;
    }

    /// Lays a whole net again.
    fn lay_again(&mut self, n: usize, pressure: Option<f32>) {
        let own = &self.ground.lines[n].own;
        self.traffic.remove(own, &self.nets[n].ways);
        let limits = Limits {
            pressure,
            ..Limits::default()
        };
        self.nets[n] = self.search().whole(n, limits);
        self.traffic.add(own, &self.nets[n].ways);
    }

    /// What it takes to look for the ways of one net.
    pub fn search(&mut self) -> Search<'_> {
        Search {
            ground: self.ground,
            prices: &self.prices,
            traffic: &self.traffic,
            beside: &self.beside,
            seeker: &mut self.seeker,
            own: None,
        }
    }

    /// For each net that is too close to others, the places where.
    pub fn meetings(&self) -> Vec<(usize, Vec<Place>)> {
        let all = self.nets.iter().enumerate().filter_map(|(n, net)| {
            let own = &self.ground.lines[n].own;
            let places: Vec<Place> = net
                .ways
                .iter()
                .flat_map(|way| self.traffic.clashes(own, way, 1))
                .collect();
            (!places.is_empty()).then_some((n, places))
        });
        all.collect()
    }

    /// The nets with a track near some places, on any layer.
    pub fn nets_near(&self, places: impl Iterator<Item = Place>) -> Vec<usize> {
        // Rough squares do, as this only says who else to try again.
        let grid = &self.ground.grid;
        let side = ((NEIGHBOUR / grid.step) as i32).max(1);
        let square = |place: Place| {
            let (_, x, y) = grid.split(place);
            (x / side, y / side)
        };
        let hot: BTreeSet<(i32, i32)> = places.map(square).collect();
        let near = |place: Place| {
            let (x, y) = square(place);
            (x - 1..=x + 1).any(|x| (y - 1..=y + 1).any(|y| hot.contains(&(x, y))))
        };
        let is_near = |net: &Net| net.ways.iter().any(|way| way.places().step_by(4).any(near));
        let nets = self.nets.iter().enumerate();
        nets.filter(|(_, net)| is_near(net)).map(|(n, _)| n).collect()
    }
}
