//! What comes after the rounds: nothing may be too close to anything any more, what that leaves open is joined
//! again with everything else as a wall, and what can be shorter gets shorter.

use std::collections::{BTreeSet, VecDeque};

use super::Watch;
use super::chain::Necks;
use super::join::Limits;
use super::pieces::{groups, trim};
use super::rounds::{Net, Try};
use super::walls::owner;
use super::way::Way;

/// What each net in the way costs when an open connection is put through others.
const THROUGH: f32 = 30.0;
/// So many nets may be put through others in turn, each because the one before has left it open.
const CHAIN: usize = 30;
/// What a place costs more after each time that nets have met there.
const MET_AGAIN: f32 = 1.0;
/// So often all open connections are tried, and so often everything is laid shorter.
const PASSES: usize = 4;
/// What a net has to get cheaper by to be worth a change: this share of its price, and at least and at most so many
/// steps. Less only moves things about, and everything near is tried again each time.
const GAIN: f32 = 0.01;
const GAINS: (f32, f32) = (0.5, 5.0);

impl Try<'_> {
    /// Has nothing too close to anything any more. `false` when it was stopped, and then something may still be.
    pub fn settle(&mut self, watch: &Watch) -> bool {
        self.take_out_meetings();
        self.traffic.history.fill(0.0);
        for n in 0..self.nets.len() {
            self.repair(n);
        }
        self.put_through(watch);
        !watch.is_stopped()
    }

    /// How many connections are still to be made.
    pub fn open(&self) -> usize {
        self.nets.iter().map(|net| net.open.len()).sum()
    }

    /// What it all costs, in steps.
    pub fn price(&self) -> f32 {
        (0..self.nets.len())
            .map(|n| self.ground.lines[n].own.weight * self.price_of(n, &self.nets[n].ways))
            .sum()
    }

    /// What ways of a net cost, in steps.
    pub fn price_of(&self, n: usize, ways: &[Way]) -> f32 {
        let (ground, own) = (self.ground, &self.ground.lines[n].own);
        let me = owner(own.net);
        let near = &ground.walls.near_pads[n];
        let price = |way: &Way| {
            let near = way
                .vias(&ground.grid)
                .filter(|(spot, _)| near.binary_search(spot).is_ok());
            self.prices
                .of(own, way, &ground.grid, |place| ground.kept.times(place, me))
                + near.count() as f32 * self.prices.near_pad
        };
        ways.iter().map(price).sum()
    }

    /// Takes out the ways that are too close to others, the worst first.
    fn take_out_meetings(&mut self) {
        loop {
            let ways = self
                .nets
                .iter()
                .enumerate()
                .flat_map(|(n, net)| (0..net.ways.len()).map(move |way| (n, way)));
            let count = |&(n, way): &(usize, usize)| {
                let own = &self.ground.lines[n].own;
                self.traffic.clashes(own, &self.nets[n].ways[way], 1).count()
            };
            let worst = ways.map(|at| (count(&at), at)).filter(|(count, _)| *count > 0).max();
            let Some((_, (n, way))) = worst else { return };
            let mut net = self.nets[n].clone();
            net.ways.remove(way);
            self.set(n, net);
        }
    }

    /// Joins what is left of a net where there is room beside everything else.
    fn repair(&mut self, n: usize) {
        let net = self.repaired(n, self.nets[n].ways.clone(), Limits::default());
        self.set(n, net);
    }

    /// A net with its open pieces joined to these ways, as far as can be. The net itself is taken off the grid for
    /// that and put back as it was.
    pub(super) fn repaired(&mut self, n: usize, mut ways: Vec<Way>, mut limits: Limits) -> Net {
        let own = self.ground.lines[n].own;
        let line = &self.ground.lines[n];
        let before = self.nets[n].ways.clone();
        self.traffic.remove(&own, &before);
        // Its ways hang on each other's order, so one alone can't be laid again.
        if line.passed.is_some() {
            let net = self.whole(n, limits);
            self.traffic.add(&own, &before);
            return net;
        }
        trim(line, &mut ways, &self.ground.pours);
        limits.most -= self.price_of(n, &ways);
        let mut necks = Necks::new(line, &self.ground.grid, &ways);
        let mut open = Vec::new();
        // What had no way at any price has none either once another group is joined.
        let mut shut_in: BTreeSet<usize> = BTreeSet::new();
        loop {
            let groups = groups(line, &ways, &self.ground.pours);
            let Some((main, rest)) = groups.split_first() else {
                break;
            };
            open = rest.iter().filter_map(|group| group.pieces.first().copied()).collect();
            let from = main.spots(line, &ways);
            let way = rest.iter().find_map(|group| {
                let first = group.pieces.first();
                if first.is_some_and(|first| shut_in.contains(first)) {
                    return None;
                }
                let way = self.join(n, &from, &group.spots(line, &ways), limits, (&ways, &necks, &[]));
                if way.is_none() && limits.most == f32::MAX {
                    shut_in.extend(first);
                }
                way
            });
            let Some(way) = way else { break };
            limits.most -= self.price_of(n, std::slice::from_ref(&way));
            necks.add(line, &self.ground.grid, &way);
            ways.push(way);
        }
        trim(line, &mut ways, &self.ground.pours);
        self.traffic.add(&own, &before);
        Net { ways, open }
    }

    /// Puts open connections through what is in their way, and lays that again beside them.
    fn put_through(&mut self, watch: &Watch) {
        for _ in 0..PASSES {
            let open: Vec<usize> = (0..self.nets.len())
                .filter(|&n| !self.nets[n].open.is_empty())
                .collect();
            let mut is_better = false;
            for n in open {
                if watch.is_stopped() || self.is_spent() {
                    return;
                }
                is_better |= self.put_one_through(n);
            }
            if !is_better {
                return;
            }
        }
    }

    /// Puts a net through what is in its way, and then in turn what that leaves open. Each time the places where nets
    /// have met cost more, so that they stop pushing each other to and fro.
    fn put_one_through(&mut self, n: usize) -> bool {
        let (before, count) = (self.nets.clone(), self.open());
        let mut todo = VecDeque::from([n]);
        for _ in 0..CHAIN {
            let Some(n) = todo.pop_front() else { break };
            if self.is_spent() {
                break;
            }
            let limits = Limits {
                pressure: Some(THROUGH),
                ..Limits::default()
            };
            let net = self.repaired(n, self.nets[n].ways.clone(), limits);
            self.set(n, net);
            let mut crossed = Vec::new();
            for (other, places) in self.meetings() {
                for place in places {
                    self.traffic.history[place as usize] += MET_AGAIN;
                }
                if other != n {
                    crossed.push(other);
                }
            }
            for &other in &crossed {
                let own = self.ground.lines[other].own;
                let mut net = self.nets[other].clone();
                net.ways
                    .retain(|way| self.traffic.clashes(&own, way, 1).next().is_none());
                self.set(other, net);
            }
            for &other in &crossed {
                self.repair(other);
                if !self.nets[other].open.is_empty() && !todo.contains(&other) {
                    todo.push_back(other);
                }
            }
        }
        self.traffic.history.fill(0.0);
        if self.open() < count && self.meetings().is_empty() {
            return true;
        }
        self.go_back_to(before);
        false
    }

    /// Lays nets again beside all others, as long as that makes them cheaper, and then those near them. It may be
    /// stopped, as nothing is too close to anything at any time.
    pub fn shorten(&mut self, mut todo: BTreeSet<usize>, watch: &Watch) {
        for _ in 0..PASSES {
            let mut next = BTreeSet::new();
            for n in todo {
                if watch.is_stopped() || self.is_spent() {
                    return;
                }
                let before = self.nets[n].ways.clone();
                // With one way both are the same.
                if before.len() > 1 {
                    self.shorten_ways(n, watch);
                }
                self.shorten_whole(n);
                self.show();
                if self.nets[n].ways != before {
                    // Only where one has gone is there room for others that was not there before.
                    next.extend(self.nets_near(before.iter().flat_map(Way::places)));
                    next.insert(n);
                }
            }
            todo = next;
        }
    }

    fn shorten_whole(&mut self, n: usize) {
        let own = self.ground.lines[n].own;
        let before = self.nets[n].clone();
        self.traffic.remove(&own, &before.ways);
        let net = self.whole(n, self.less_than(n, &before));
        self.traffic.add(&own, &before.ways);
        self.take_if_better(n, net);
    }

    /// Takes out one way of a net at a time, and looks for a better one between the two parts.
    fn shorten_ways(&mut self, n: usize, watch: &Watch) {
        let mut at = 0;
        while at < self.nets[n].ways.len() {
            // A supply with a hundred pads takes minutes by itself.
            if watch.is_stopped() || self.is_spent() {
                return;
            }
            let mut rest = self.nets[n].ways.clone();
            rest.remove(at);
            let net = self.repaired(n, rest, self.less_than(n, &self.nets[n]));
            at = if self.take_if_better(n, net) { 0 } else { at + 1 };
        }
    }

    fn less_than(&self, n: usize, net: &Net) -> Limits {
        // What is not whole may cost more once it is.
        let most = if net.open.is_empty() {
            let price = self.price_of(n, &net.ways);
            price - (price * GAIN).clamp(GAINS.0, GAINS.1)
        } else {
            f32::MAX
        };
        Limits {
            most,
            ..Limits::default()
        }
    }

    fn take_if_better(&mut self, n: usize, net: Net) -> bool {
        let before = &self.nets[n];
        let (is, was) = (self.price_of(n, &net.ways), self.price_of(n, &before.ways));
        let is_better = net.open.len() < before.open.len() || net.open.len() == before.open.len() && is < was - GAINS.0;
        if is_better {
            self.set(n, net);
        }
        is_better
    }
}
