//! From an empty paper to the best drawing found: blocks are placed one after another, and then each is taken off and
//! placed again as long as that helps. This is done from several beginnings. In the best of them, neighbours are then
//! placed again two at a time, as one often stands where the other should be.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

use super::joining::{FORCED, join};
use super::placing::{Floods, place};
use super::scene::Scene;
use super::sketch::Sketch;
use crate::squares::Cell;
use crate::{Error, Watch};

/// How many orders to place the blocks in are tried.
const BEGINNINGS: usize = 8;
/// How far apart large parts are at first, for one beginning after another, so that there is room for what goes
/// between them.
const AIR: [i32; 4] = [0, 12, 6, 18];
/// How often every block is placed again at most.
const ROUNDS: usize = 4;
/// A drawing with more joints than this is made from half as many beginnings.
const LARGE: usize = 150;
/// How many of the drawings are improved by pairs.
const IMPROVED: usize = 4;
/// Nets with more blocks than this make no pairs, as they would make too many.
const NEIGHBOURS: usize = 5;

/// How many steps from a flag without room others are looked at that may be in its way.
const IN_THE_WAY: i32 = 10;

/// Follows the work of several threads.
pub(super) struct Steps<'a> {
    pub watch: Watch<'a>,
    pub done: AtomicUsize,
    pub of: usize,
}

impl Steps<'_> {
    pub fn count(blocks: usize) -> usize {
        blocks * (BEGINNINGS * (ROUNDS + 1) + IMPROVED * (ROUNDS + 1))
    }

    pub fn finish(&self) {
        self.watch.tell(self.of, self.of);
    }

    fn step(&self, by: usize) -> Result<(), Error> {
        self.watch.check()?;
        let done = self.done.fetch_add(by, Ordering::Relaxed) + by;
        self.watch.tell(done.min(self.of.saturating_sub(1)), self.of);
        Ok(())
    }
}

/// `None` if there was no room for a block, which only happens when paper is far too small.
pub(super) fn draw(scene: &Scene, steps: &Steps) -> Result<Option<Sketch>, Error> {
    let joints: usize = scene.blocks.iter().map(|block| block.variants[0].joints.len()).sum();
    let share = if joints > LARGE { 2 } else { 1 };
    let tries: Result<Vec<_>, Error> = (0..BEGINNINGS / share)
        .into_par_iter()
        .map(|n| from_beginning(scene, steps, n))
        .collect();
    let mut best: Vec<Work> = tries?.into_iter().flatten().collect();
    best.sort_by_key(|work| work.cost);
    best.truncate(IMPROVED / share);
    best.dedup_by_key(|work| work.cost);
    let better: Result<Vec<Work>, Error> = best.into_par_iter().map(|work| by_pairs(work, steps)).collect();
    Ok(better?.into_iter().min_by_key(|work| work.cost).map(|work| work.sketch))
}

/// A drawing that is being improved.
struct Work<'a> {
    scene: &'a Scene<'a>,
    floods: Floods,
    order: Vec<usize>,
    sketch: Sketch,
    cost: i32,
}

fn from_beginning<'a>(scene: &'a Scene, steps: &Steps, beginning: usize) -> Result<Option<Work<'a>>, Error> {
    let mut work = Work {
        scene,
        floods: Floods::default(),
        order: order(scene, beginning),
        sketch: Sketch::new(scene),
        cost: 0,
    };
    for block in work.order.clone() {
        steps.step(1)?;
        match place(&work.sketch, scene, &mut work.floods, block, AIR[beginning % AIR.len()]) {
            Some(next) => work.sketch = next,
            None => return Ok(None),
        }
    }
    work.cost = work.sketch.cost(scene);
    let mut rounds = 0;
    loop {
        let before = work.cost;
        for block in work.order.clone() {
            steps.step(1)?;
            work.place_again(&[block]);
        }
        work.join_again();
        rounds += 1;
        if work.cost == before || rounds == ROUNDS {
            break;
        }
    }
    steps.step((ROUNDS - rounds) * work.order.len())?;
    Ok(Some(work))
}

fn by_pairs<'a>(mut work: Work<'a>, steps: &Steps) -> Result<Work<'a>, Error> {
    let count = work.scene.blocks.len();
    let signals = (0..work.scene.nets.len()).filter(|&net| !work.scene.is_supply(net));
    let nets = signals
        .map(|net| &work.scene.nets[net].blocks)
        .filter(|blocks| blocks.len() <= NEIGHBOURS);
    let pairs: BTreeSet<(usize, usize)> = nets
        .flat_map(|blocks| blocks.iter().flat_map(|&a| blocks.iter().map(move |&b| (a, b))))
        .filter(|(a, b)| a != b)
        .collect();
    for round in 0..ROUNDS / 2 {
        let before = work.cost;
        for &(a, b) in &pairs {
            steps.step(0)?;
            work.place_again(&[a, b]);
        }
        for block in 0..count {
            steps.step(2)?;
            work.place_again(&[block]);
        }
        work.join_again();
        if work.cost == before {
            steps.step((ROUNDS / 2 - round - 1) * 2 * count)?;
            break;
        }
    }
    steps.step(count)?;
    Ok(work)
}

impl Work<'_> {
    /// Takes blocks off and places them again, one after another.
    fn place_again(&mut self, blocks: &[usize]) {
        let mut without = self.sketch.clone();
        for &block in blocks {
            for net in without.lift(self.scene, block) {
                join(&mut without, self.scene, self.floods.first(), net);
            }
        }
        let mut again = Some(without);
        for &block in blocks {
            again = again.and_then(|sketch| place(&sketch, self.scene, &mut self.floods, block, 0));
        }
        self.keep_better(again);
    }

    /// Lays the wires of each net again.
    fn join_again(&mut self) {
        for net in (0..self.scene.nets.len()).filter(|&net| self.scene.nets[net].blocks.len() > 1) {
            let mut again = self.sketch.clone();
            again.clear(self.scene, net);
            join(&mut again, self.scene, self.floods.first(), net);
            self.keep_better(Some(again));
        }
        self.make_room();
    }

    /// Where a flag found no room, its net goes first and the one that is in its way after it.
    fn make_room(&mut self) {
        let forced: BTreeSet<(usize, Cell)> = self
            .sketch
            .flags
            .iter()
            .filter(|flag| flag.cost >= FORCED)
            .map(|flag| (flag.net, flag.at))
            .collect();
        for (net, at) in forced {
            let near = self.sketch.flags.iter().filter(|flag| flag.net != net);
            let near = near.filter(|flag| (flag.at.x - at.x).abs() + (flag.at.y - at.y).abs() <= IN_THE_WAY);
            for other in near.map(|flag| flag.net).collect::<BTreeSet<_>>() {
                let mut again = self.sketch.clone();
                again.clear(self.scene, net);
                again.clear(self.scene, other);
                join(&mut again, self.scene, self.floods.first(), net);
                join(&mut again, self.scene, self.floods.first(), other);
                self.keep_better(Some(again));
            }
        }
    }

    fn keep_better(&mut self, other: Option<Sketch>) {
        if let Some(other) = other
            && other.cost(self.scene) < self.cost
        {
            self.cost = other.cost(self.scene);
            self.sketch = other;
        }
    }
}

/// The largest block first, and then always the one that has most to do with those before it. Each beginning after
/// the first weighs that a little differently.
fn order(scene: &Scene, beginning: usize) -> Vec<usize> {
    let count = scene.blocks.len();
    let pins = |n: usize| scene.blocks[n].variants[0].joints.len();
    let shake = |n: usize| 1.0 + if beginning == 0 { 0.0 } else { noise(beginning, n) };
    let first = (0..count).max_by(|&a, &b| {
        let weight = |n: usize| pins(n) as f64 * shake(n);
        weight(a).total_cmp(&weight(b)).then(b.cmp(&a))
    });
    let mut order: Vec<usize> = first.into_iter().collect();
    while order.len() < count {
        let pull = |n: usize| -> f64 {
            let signals = scene.blocks[n].nets.iter().filter(|&&net| !scene.is_supply(net));
            let shared = signals.map(|&net| {
                let on = &scene.nets[net].blocks;
                let placed = on.iter().filter(|block| order.contains(block)).count();
                placed as f64 / (on.len().max(2) - 1) as f64
            });
            shared.sum::<f64>() * shake(n) + pins(n) as f64 * 1e-3
        };
        let rest = (0..count).filter(|n| !order.contains(n));
        let next = rest.max_by(|&a, &b| pull(a).total_cmp(&pull(b)).then(b.cmp(&a)));
        order.extend(next);
    }
    order
}

/// A number from 0 to 1 that is always the same for the same two (the finaliser of SplitMix64).
fn noise(beginning: usize, n: usize) -> f64 {
    let mut z = (beginning as u64 * 1_000_003 + n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}
