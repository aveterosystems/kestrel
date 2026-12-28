//! From an empty paper to the best drawing found: blocks are placed one after another, and then each is taken off and
//! placed again as long as that helps. This is done from several beginnings. In the best of them, neighbours are then
//! placed again two at a time, as one often stands where the other should be.

use std::collections::BTreeSet;

use rayon::prelude::*;

use super::candidates::Floods;
use super::effort::{Effort, ROUNDS};
use super::joining::{FORCED, join};
use super::placing::{Limits, place};
use super::progress::Steps;
use super::scene::Scene;
use super::sketch::{Before, Sketch};
use crate::Error;
use crate::squares::{Area, Cell};

/// How far apart large parts are at first, for one beginning after another, so that there is room for what goes
/// between them.
const AIR: [i32; 4] = [0, 12, 6, 18];
/// Nets with more blocks than this make no pairs, as they would make too many.
const NEIGHBOURS: usize = 5;
/// Two blocks with more joints than this make no pair: the others go by them.
const ANCHOR: usize = 8;

/// How much too dear a place may seem before its wires are drawn.
const UNSURE: i32 = 12;
/// How many steps from something that moved others may find a better place.
const NEAR: i32 = 8;
/// How many steps from a flag without room others are looked at, and corners of wires, that may be in its way.
const IN_THE_WAY: i32 = 10;

/// `None` if there was no room for a block, which only happens when paper is far too small.
pub(super) fn draw(scene: &Scene, steps: &Steps) -> Result<Option<Sketch>, Error> {
    let effort = Effort::on(scene);
    let works = (0..effort.beginnings).into_par_iter();
    let works = works.map(|n| from_beginning(scene, steps, n));
    let works = works.collect::<Result<Vec<_>, Error>>()?;
    let works = best(works.into_iter().flatten(), effort.promising).into_par_iter();
    let works = works.map(|work| by_rounds(work, ROUNDS - 1, steps));
    let works = best(works.collect::<Result<Vec<_>, Error>>()?, effort.improved).into_par_iter();
    let works = works.map(|work| by_pairs(work, steps));
    let works = best(works.collect::<Result<Vec<_>, Error>>()?, 1);
    Ok(works.into_iter().next().map(|work| work.sketch))
}

/// The best few of some drawings, without those that came out alike.
fn best<'a>(works: impl IntoIterator<Item = Work<'a>>, count: usize) -> Vec<Work<'a>> {
    let mut works: Vec<Work> = works.into_iter().collect();
    works.sort_by_key(|work| work.cost);
    works.dedup_by_key(|work| work.cost);
    works.truncate(count);
    works
}

/// A drawing that is being improved.
struct Work<'a> {
    scene: &'a Scene<'a>,
    floods: Floods,
    order: Vec<usize>,
    sketch: Sketch,
    cost: i32,
    /// How many changes there have been, and at which of them something last changed around each block.
    changes: usize,
    changed: Vec<usize>,
    /// The change up to which each block was tried on its own.
    tried: Vec<usize>,
}

fn from_beginning<'a>(scene: &'a Scene, steps: &Steps, beginning: usize) -> Result<Option<Work<'a>>, Error> {
    let mut work = Work {
        scene,
        floods: Floods::default(),
        order: order(scene, beginning),
        sketch: Sketch::new(scene, scene.paper()),
        cost: 0,
        changes: 1,
        changed: vec![1; scene.blocks.len()],
        tried: vec![0; scene.blocks.len()],
    };
    let limits = Limits {
        air: AIR[beginning % AIR.len()],
        most: i32::MAX,
        tries: Effort::on(scene).tries,
    };
    for block in work.order.clone() {
        steps.step(1)?;
        if !place(&mut work.sketch, scene, &mut work.floods, block, limits) {
            return Ok(None);
        }
    }
    work.sketch.canvas.settle();
    work.cost = work.sketch.cost(scene);
    Ok(Some(by_rounds(work, 1, steps)?))
}

/// Places every block again and again, as long as that helps.
fn by_rounds<'a>(mut work: Work<'a>, rounds: usize, steps: &Steps) -> Result<Work<'a>, Error> {
    for round in 0..rounds {
        let before = work.cost;
        for block in work.order.clone() {
            steps.step(1)?;
            work.place_if_changed(block);
        }
        work.join_again();
        if work.cost == before {
            steps.step((rounds - round - 1) * work.order.len())?;
            break;
        }
    }
    Ok(work)
}

fn by_pairs<'a>(mut work: Work<'a>, steps: &Steps) -> Result<Work<'a>, Error> {
    let count = work.scene.blocks.len();
    let is_large = |block: usize| work.scene.blocks[block].variants[0].joints.len() > ANCHOR;
    let signals = (0..work.scene.nets.len()).filter(|&net| !work.scene.is_supply(net));
    let nets = signals
        .map(|net| &work.scene.nets[net].blocks)
        .filter(|blocks| blocks.len() <= NEIGHBOURS);
    let pairs: BTreeSet<(usize, usize)> = nets
        .flat_map(|blocks| blocks.iter().flat_map(|&a| blocks.iter().map(move |&b| (a, b))))
        .filter(|&(a, b)| a != b && !(is_large(a) && is_large(b)))
        .collect();
    let mut pairs: Vec<((usize, usize), usize)> = pairs.into_iter().map(|pair| (pair, 0)).collect();
    for round in 0..ROUNDS / 2 {
        let before = work.cost;
        for ((a, b), tried) in &mut pairs {
            steps.step(0)?;
            if work.has_changed(&[*a, *b], tried) {
                work.place_again(&[*a, *b]);
            }
        }
        for block in 0..count {
            steps.step(2)?;
            work.place_if_changed(block);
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
    /// Whether anything has changed around some blocks since that was `tried`, which it notes as done now.
    fn has_changed(&self, blocks: &[usize], tried: &mut usize) -> bool {
        let last = std::mem::replace(tried, self.changes);
        blocks.iter().any(|&block| self.changed[block] > last)
    }

    fn place_if_changed(&mut self, block: usize) {
        let mut tried = self.tried[block];
        if self.has_changed(&[block], &mut tried) {
            self.tried[block] = tried;
            self.place_again(&[block]);
        }
    }

    /// Takes blocks off and places them again, one after another.
    fn place_again(&mut self, blocks: &[usize]) {
        let areas = self.areas(blocks);
        let before = self.sketch.now();
        for &block in blocks {
            for net in self.sketch.lift(self.scene, block) {
                join(&mut self.sketch, self.scene, self.floods.first(), net);
            }
        }
        let limits = Limits {
            air: 0,
            most: self.cost - self.sketch.cost(self.scene) + UNSURE,
            tries: if blocks.len() > 1 {
                Effort::on(self.scene).pair_tries
            } else {
                Effort::on(self.scene).tries
            },
        };
        let mut place = |&block| place(&mut self.sketch, self.scene, &mut self.floods, block, limits);
        if !blocks.iter().all(&mut place) {
            self.sketch.back_to(before);
        } else if self.keep_better(before) {
            let areas = [areas, self.areas(blocks)].concat();
            self.note_change(blocks, &areas);
        }
    }

    fn areas(&self, blocks: &[usize]) -> Vec<Area> {
        let placed = blocks
            .iter()
            .filter_map(|&block| self.sketch.variant(self.scene, block));
        placed.map(|(variant, spot)| variant.area().moved(spot.at)).collect()
    }

    /// Notes what may find a better place now: the neighbours of these blocks, by a signal or on the paper.
    fn note_change(&mut self, blocks: &[usize], areas: &[Area]) {
        self.changes += 1;
        for other in 0..self.scene.blocks.len() {
            let is_joined = |net: &usize| {
                !self.scene.is_supply(*net) && blocks.iter().any(|&block| self.scene.blocks[block].nets.contains(net))
            };
            let is_near = |area: &Area| areas.iter().any(|moved| moved.gap(area) <= NEAR);
            if self.scene.blocks[other].nets.iter().any(is_joined) || self.areas(&[other]).iter().any(is_near) {
                self.changed[other] = self.changes;
            }
        }
    }

    /// Lays the wires of each net again.
    fn join_again(&mut self) {
        for net in (0..self.scene.nets.len()).filter(|&net| self.scene.nets[net].blocks.len() > 1) {
            self.lay_again(&[net]);
        }
        self.make_room();
    }

    /// The flags that lie on something else, by their nets and places.
    fn forced(&self) -> BTreeSet<(usize, Cell)> {
        let forced = self.sketch.flags.iter().filter(|flag| flag.cost >= FORCED);
        forced.map(|flag| (flag.net, flag.at)).collect()
    }

    /// Where a flag found no room, its net goes first and the one that is in its way after it. If that isn't enough, a
    /// block beside it goes somewhere else.
    fn make_room(&mut self) {
        for (net, at) in self.forced() {
            let is_near = |cell: Cell| (cell.x - at.x).abs() + (cell.y - at.y).abs() <= IN_THE_WAY;
            let flags = self.sketch.flags.iter().map(|flag| (flag.net, flag.at));
            let corners = self.sketch.routes.iter();
            let corners = corners.flat_map(|route| route.path.iter().map(|&cell| (route.net, cell)));
            let near = flags
                .chain(corners)
                .filter(|&(other, cell)| other != net && is_near(cell));
            for other in near.map(|(other, _)| other).collect::<BTreeSet<_>>() {
                self.lay_again(&[net, other]);
            }
        }
        for (net, at) in self.forced() {
            let there = Area { min: at, max: at };
            let gap = |&block: &usize| self.areas(&[block]).iter().map(|area| area.gap(&there)).min();
            let near = (0..self.scene.blocks.len()).filter(|block| gap(block).is_some_and(|gap| gap <= IN_THE_WAY));
            let mut near: Vec<usize> = near.collect();
            // The smallest first, as it finds another place most easily.
            near.sort_by_key(|&block| self.scene.blocks[block].variants[0].joints.len());
            near.into_iter().any(|block| self.give_way(net, block));
        }
    }

    /// Takes a block off, joins a net while there is room, and then places the block again.
    fn give_way(&mut self, net: usize, block: usize) -> bool {
        let before = self.sketch.now();
        let areas = self.areas(&[block]);
        self.sketch.clear(self.scene, net);
        let nets = self.sketch.lift(self.scene, block);
        for net in [net].into_iter().chain(nets.into_iter().filter(|&other| other != net)) {
            join(&mut self.sketch, self.scene, self.floods.first(), net);
        }
        let limits = Limits {
            air: 0,
            most: i32::MAX,
            tries: Effort::on(self.scene).tries,
        };
        if !place(&mut self.sketch, self.scene, &mut self.floods, block, limits) {
            self.sketch.back_to(before);
            return false;
        }
        let is_better = self.keep_better(before);
        if is_better {
            let areas = [areas, self.areas(&[block])].concat();
            self.note_change(&[block], &areas);
        }
        is_better
    }

    /// Lays the wires of some nets again, one net after another.
    fn lay_again(&mut self, nets: &[usize]) {
        let before = self.sketch.now();
        nets.iter().for_each(|&net| self.sketch.clear(self.scene, net));
        for &net in nets {
            join(&mut self.sketch, self.scene, self.floods.first(), net);
        }
        self.keep_better(before);
    }

    /// Goes back to the drawing as it was before, unless it's better now.
    fn keep_better(&mut self, before: Before) -> bool {
        let cost = self.sketch.cost(self.scene);
        let is_better = cost < self.cost;
        if is_better {
            self.cost = cost;
            self.sketch.canvas.settle();
        } else {
            self.sketch.back_to(before);
        }
        is_better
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
