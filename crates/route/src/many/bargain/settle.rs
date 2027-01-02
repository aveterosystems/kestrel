//! What comes after the rounds: nothing may be too close to anything any more, what that leaves open is joined
//! again with everything else as a wall, and what can be shorter gets shorter.

use std::collections::{BTreeSet, VecDeque};

use crate::many::Watch;
use crate::many::bargain::gather::{ALONE, Bundles};
use crate::many::bargain::rounds::{Net, Try};
use crate::many::board::ground::Ground;
use crate::many::board::walls::owner;
use crate::many::search::join::Limits;
use crate::many::search::prices::Prices;
use crate::many::search::way::{Step, Way};

/// What each net in the way costs when an open connection is put through others.
const THROUGH: f32 = 30.0;
/// So many nets may be put through others in turn, each because the one before has left it open.
const CHAIN: usize = 30;
/// What a place costs more after each time that nets have met there.
const MET_AGAIN: f32 = 1.0;
/// So often all open connections are tried.
const PASSES: usize = 4;
/// So often everything is laid shorter, and then again in bundles. More of either takes longer and changes next to
/// nothing.
const SHORTER: usize = 1;
const TOGETHER: usize = 2;
/// What a net has to get cheaper by to be worth a change: this share of its price, and at least and at most so many
/// steps. Less only moves things about, and everything near is tried again each time.
const GAIN: f32 = 0.01;
const GAINS: (f32, f32) = (0.5, 5.0);
/// So many places one search for a shorter way may look at, and one for a way beside others. Those that go on for longer
/// took more than half of all the time, and found next to nothing.
const SHORTER_WORK: u64 = 200_000;
const TOGETHER_WORK: u64 = 50_000;
/// So many places one search for what the rounds left open may look at. What is free is found well before that. To be sure
/// that nothing is takes ten times as long, and the net goes through others next anyway.
const REPAIR_WORK: u64 = 50_000;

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

    /// The same for the supplies that were laid first. A signal may not take the place of one of them, as nobody can lay
    /// a broad run through what is there by then.
    fn open_that_stay(&self) -> usize {
        self.stays.iter().map(|&n| self.nets[n].open.len()).sum()
    }

    /// What it all costs, in steps.
    pub fn price(&self) -> f32 {
        (0..self.nets.len())
            .map(|n| self.ground.lines[n].own.weight * self.price_of(n, &self.nets[n].ways))
            .sum()
    }

    /// What ways of a net cost, in steps.
    pub fn price_of(&self, n: usize, ways: &[Way]) -> f32 {
        price_of(self.ground, &self.prices, &self.traffic.bundles, n, ways)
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
            // Of two that meet, the one that stays is not the one to go.
            let stays = |n: usize| self.stays.contains(&n);
            let meeting = ways
                .map(|at| (!stays(at.0), count(&at), at))
                .filter(|(_, count, _)| *count > 0);
            let worst = meeting.max().map(|(_, count, at)| (count, at));
            let Some((_, (n, way))) = worst else { return };
            let mut net = self.nets[n].clone();
            net.ways.remove(way);
            self.set(n, net);
        }
    }

    /// Joins what is left of a net where there is room beside everything else.
    fn repair(&mut self, n: usize) {
        let limits = Limits {
            most_work: REPAIR_WORK,
            ..Limits::default()
        };
        let net = self.repaired(n, self.nets[n].ways.clone(), limits);
        self.set(n, net);
    }

    /// A net with its open pieces joined to these ways, as far as can be. The net itself is taken off the grid for
    /// that and put back as it was.
    fn repaired(&mut self, n: usize, ways: Vec<Way>, limits: Limits) -> Net {
        let own = &self.ground.lines[n].own;
        self.traffic.remove(own, &self.nets[n].ways);
        let net = self.search().repaired(n, ways, limits);
        self.traffic.add(own, &self.nets[n].ways);
        net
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
        let (before, count, stay) = (self.nets.clone(), self.open(), self.open_that_stay());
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
        if self.open() < count && self.open_that_stay() <= stay && self.meetings().is_empty() {
            return true;
        }
        self.go_back_to(before);
        false
    }

    /// Lays nets again beside all others, as long as that makes them cheaper, and then those near them. It may be
    /// stopped, as nothing is too close to anything at any time.
    pub fn shorten(&mut self, mut todo: BTreeSet<usize>, watch: &Watch) {
        let passes = if self.traffic.bundles.are_for_all() {
            TOGETHER
        } else {
            SHORTER
        };
        for _ in 0..passes {
            let mut next = BTreeSet::new();
            // Those that were laid narrower than they want to be come first, while there is room for them.
            let wide = |n: &usize| self.ground.lines[*n].own.is_narrow_anywhere();
            let (first, rest): (Vec<usize>, Vec<usize>) = todo.into_iter().partition(wide);
            for n in first.into_iter().chain(rest) {
                if self.stays.contains(&n) {
                    continue;
                }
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

    /// Lays tracks that go the same way side by side, as long as that makes nothing much longer.
    pub fn gather(&mut self, watch: &Watch) {
        self.prices.via *= ALONE;
        let mut bundles = Bundles::new(&self.ground.grid, None);
        for (line, net) in self.ground.lines.iter().zip(&self.nets) {
            bundles.add(&self.ground.grid, owner(line.own.net), &net.ways);
        }
        self.traffic.bundles = bundles;
        self.shorten((0..self.nets.len()).collect(), watch);
        self.traffic.bundles = Bundles::default();
    }

    fn shorten_whole(&mut self, n: usize) {
        let own = self.ground.lines[n].own;
        let before = self.nets[n].clone();
        self.traffic.remove(&own, &before.ways);
        let limits = self.less_than(n, &before);
        let net = self.search().whole(n, limits);
        self.traffic.add(&own, &before.ways);
        self.take_if_better(n, net);
    }

    /// Takes out one way of a net at a time, and looks for a better one between the two parts.
    fn shorten_ways(&mut self, n: usize, watch: &Watch) {
        let (mut at, mut tried) = (0, 0);
        // Once round without a gain is the end. Beginning again with the first after each one takes several times as
        // long for a ground with many pads, and finds the same.
        while tried < self.nets[n].ways.len() {
            // A supply with a hundred pads takes minutes by itself.
            if watch.is_stopped() || self.is_spent() {
                return;
            }
            at %= self.nets[n].ways.len();
            let mut rest = self.nets[n].ways.clone();
            rest.remove(at);
            let net = self.repaired(n, rest, self.less_than(n, &self.nets[n]));
            // The new way is the last, so the next one is in the place of the one taken out.
            if self.take_if_better(n, net) {
                tried = 0;
            } else {
                (at, tried) = (at + 1, tried + 1);
            }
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
        let most_work = match self.traffic.bundles.are_for_all() {
            true => TOGETHER_WORK,
            false => SHORTER_WORK,
        };
        Limits {
            most,
            most_work,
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

/// What ways of a net cost, in steps.
pub(in crate::many) fn price_of(ground: &Ground, prices: &Prices, bundles: &Bundles, n: usize, ways: &[Way]) -> f32 {
    let line = &ground.lines[n];
    let own = &line.own;
    let me = owner(own.net);
    let near = &ground.walls.near_pads[n];
    let price = |way: &Way| {
        let near = way
            .vias(&ground.grid)
            .filter(|(spot, _)| near.binary_search(spot).is_ok());
        let more = |to: Step, way| {
            let (place, brush) = (to.place(), own.track(to.is_narrow()));
            let askew = if line.is_askew(place, way) { prices.askew } else { 1.0 };
            let beside = match bundles.is_empty() {
                true => 1.0,
                false => bundles.times(&ground.grid, me, &ground.pitches[brush], place, way),
            };
            ground.kept.times(place, me) * askew * beside
        };
        let stray = |spot| {
            let alone = match bundles.is_empty() {
                true => 1.0,
                false => bundles.via_times(&ground.grid, me, ground.rows[own.via], spot),
            };
            alone + ground.via_lines.times(spot) - 2.0
        };
        let stray: f32 = match line.has_area() {
            true => 0.0,
            false => way.vias(&ground.grid).map(|(spot, _)| stray(spot)).sum(),
        };
        let vias = near.count() as f32 * prices.near_pad + stray * prices.via;
        prices.of(own, way, &ground.grid, more) + vias
    };
    ways.iter().map(price).sum()
}
