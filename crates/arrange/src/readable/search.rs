//! From an empty paper to the best drawing found: blocks are placed one after another, and then each is taken off and
//! placed again as long as that helps. This is done from several beginnings, and the best drawing is kept.

use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

use super::joining::join;
use super::placing::{Floods, place};
use super::scene::Scene;
use super::sketch::Sketch;
use crate::{Error, Watch};

/// How many orders to place the blocks in are tried.
const BEGINNINGS: usize = 8;
/// How often every block is placed again at most.
const ROUNDS: usize = 4;

/// Follows the work of several threads.
pub(super) struct Steps<'a> {
    pub watch: Watch<'a>,
    pub done: AtomicUsize,
    pub of: usize,
}

impl Steps<'_> {
    pub fn count(blocks: usize) -> usize {
        blocks * BEGINNINGS * (ROUNDS + 1)
    }

    fn step(&self, by: usize) -> Result<(), Error> {
        self.watch.check()?;
        let done = self.done.fetch_add(by, Ordering::Relaxed) + by;
        self.watch.tell(done.min(self.of), self.of);
        Ok(())
    }
}

/// `None` if there was no room for a block, which only happens when paper is far too small.
pub(super) fn draw(scene: &Scene, steps: &Steps) -> Result<Option<Sketch>, Error> {
    let tries: Vec<Result<Option<(i32, Sketch)>, Error>> = (0..BEGINNINGS)
        .into_par_iter()
        .map(|n| from_beginning(scene, steps, n))
        .collect();
    let mut best: Option<(i32, Sketch)> = None;
    for found in tries {
        let Some(found) = found? else { continue };
        if best.as_ref().is_none_or(|best| found.0 < best.0) {
            best = Some(found);
        }
    }
    Ok(best.map(|best| best.1))
}

fn from_beginning(scene: &Scene, steps: &Steps, beginning: usize) -> Result<Option<(i32, Sketch)>, Error> {
    let mut floods = Floods::default();
    let mut sketch = Sketch::new(scene);
    let order = order(scene, beginning);
    for &block in &order {
        steps.step(1)?;
        match place(&sketch, scene, &mut floods, block) {
            Some(next) => sketch = next,
            None => return Ok(None),
        }
    }
    let mut cost = sketch.cost(scene);
    for round in 0..ROUNDS {
        let before = cost;
        for &block in &order {
            steps.step(1)?;
            let mut without = sketch.clone();
            for net in without.lift(scene, block) {
                join(&mut without, scene, floods.first(), net);
            }
            keep_better(
                scene,
                &mut sketch,
                &mut cost,
                place(&without, scene, &mut floods, block),
            );
        }
        for net in 0..scene.nets.len() {
            if scene.nets[net].blocks.len() > 1 {
                let mut again = sketch.clone();
                again.clear(scene, net);
                join(&mut again, scene, floods.first(), net);
                keep_better(scene, &mut sketch, &mut cost, Some(again));
            }
        }
        if cost == before {
            steps.step((ROUNDS - round - 1) * order.len())?;
            break;
        }
    }
    Ok(Some((cost, sketch)))
}

fn keep_better(scene: &Scene, sketch: &mut Sketch, cost: &mut i32, other: Option<Sketch>) {
    if let Some(other) = other
        && other.cost(scene) < *cost
    {
        *cost = other.cost(scene);
        *sketch = other;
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
