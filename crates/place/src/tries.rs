//! Starts many times from other settings on all cores, and keeps the best few that differ.
//!
//! Which settings suit a board is not known before, so they are drawn by chance, as random search finds good ones
//! sooner than a grid does: J. Bergstra and Y. Bengio, "Random search for hyper-parameter optimization", Journal of
//! Machine Learning Research 13, 2012. The better part goes on and the rest is dropped, as in successive halving:
//! K. Jamieson and A. Talwalkar, AISTATS 2016.

use std::time::Instant;

use ecad_model::{Nm, Point, to_mm};
use rayon::prelude::*;

use crate::anneal::{Anneal, Schedule, Weights};
use crate::dice::Dice;
use crate::global::{Settings, global};
use crate::measure::{USUAL, score};
use crate::request::Progress;
use crate::scene::{Scene, Spot};
use crate::settle::{is_settled, settle};

/// A layout with nothing in the wrong place, and what it costs with the usual weights.
#[derive(Clone)]
pub(crate) struct Found {
    pub spots: Vec<Spot>,
    pub cost: f64,
}

/// What stops the work before its end.
pub(crate) struct Limit<'a> {
    pub progress: &'a Progress<'a>,
    pub until: Option<Instant>,
}

impl Limit<'_> {
    pub fn goes_on(&self) -> bool {
        !self.progress.is_stopped() && self.until.is_none_or(|until| Instant::now() < until)
    }
}

/// The steps of the first and the second round, and how many moves of each body a step has.
const FIRST_STEPS: usize = 40;
const STEPS: usize = 100;
const MOVES: usize = 30;

/// The layouts that were found, the best first. Each is given to `tell` as soon as there is one.
pub(crate) fn tries(scene: &Scene, seed: u64, count: usize, limit: &Limit, tell: impl Fn(&Found) + Sync) -> Vec<Found> {
    let count = count.max(1);
    let kept = count.div_ceil(4);
    limit.progress.begin(count + kept);
    let first: Vec<Option<Found>> = (0..count as u64)
        .into_par_iter()
        .map(|n| {
            // When the time is up at once there is still one layout, if a rough one.
            if limit.progress.is_stopped() || n > 0 && !limit.goes_on() {
                return None;
            }
            let found = first_round(scene, Dice::new(seed, n), limit);
            found.iter().for_each(&tell);
            limit.progress.step();
            found
        })
        .collect();
    let mut first: Vec<Found> = first.into_iter().flatten().collect();
    in_order(&mut first);
    let again: Vec<Option<Found>> = first[..kept.min(first.len())]
        .par_iter()
        .enumerate()
        .map(|(n, found)| {
            if !limit.goes_on() {
                return None;
            }
            let better = second_round(scene, found, Dice::new(seed, (count + n) as u64), limit);
            better.iter().for_each(&tell);
            limit.progress.step();
            better
        })
        .collect();
    first.extend(again.into_iter().flatten());
    in_order(&mut first);
    first
}

fn in_order(found: &mut [Found]) {
    found.sort_by(|a, b| a.cost.total_cmp(&b.cost));
}

fn first_round(scene: &Scene, mut dice: Dice, limit: &Limit) -> Option<Found> {
    let weights = Weights {
        crossing: USUAL.crossing * dice.between(0.3, 2.0),
        ..USUAL
    };
    // Half of the room between two bodies is round each.
    let spare = to_mm(scene.spare.most()) / 2.0;
    let settings = Settings {
        crossing: weights.crossing,
        halo: dice.between(0.0, 0.5).max(spare * dice.between(0.5, 1.0)),
    };
    // Some designs come out better from anywhere than from where the pull of the wires leads.
    let spots = if dice.below(4) == 0 {
        scattered(scene, &mut dice)
    } else {
        global(scene, settings, &mut dice, || limit.goes_on())
    };
    // Between only bettering the start and nearly forgetting it.
    let heat = dice.unit();
    let schedule = Schedule {
        from: 0.7 * 15f64.powf(heat),
        to: 0.03,
        steps: FIRST_STEPS,
        moves: MOVES,
        soft: 0.3 * 0.03f64.powf(heat),
    };
    let halo = dice.between(0.5, 1.5);
    let mut anneal = Anneal::new(scene, spots, weights, halo, dice);
    anneal.run(schedule, || limit.goes_on());
    finished(scene, anneal, limit)
}

/// Every body anywhere in the middle half of the board.
fn scattered(scene: &Scene, dice: &mut Dice) -> Vec<Spot> {
    let bounds = scene.ground.bounds;
    let size = bounds.max - bounds.min;
    let mut spots = scene.starts();
    for &body in &scene.movable {
        let mut within = |length: Nm| (length as f64 * dice.between(0.25, 0.75)) as Nm;
        let by = Point::new(within(size.x), within(size.y));
        spots[body] = Spot {
            at: scene.on_grid(bounds.min + by),
            turn: dice.below(scene.bodies[body].poses.len()) as u8,
        };
    }
    spots
}

fn second_round(scene: &Scene, found: &Found, dice: Dice, limit: &Limit) -> Option<Found> {
    let mut anneal = Anneal::new(scene, found.spots.clone(), USUAL, 1.0, dice);
    let schedule = Schedule {
        from: 0.7,
        to: 0.02,
        steps: STEPS,
        moves: MOVES * 2,
        soft: 0.3,
    };
    anneal.run(schedule, || limit.goes_on());
    finished(scene, anneal, limit)
}

/// Takes the last overlaps out and makes the best of what is left, without making new ones.
fn finished(scene: &Scene, mut anneal: Anneal, limit: &Limit) -> Option<Found> {
    anneal.spots = settle(scene, &anneal.spots)?;
    let settled = anneal.spots.clone();
    let mut anneal = Anneal::new(
        scene,
        settled,
        Weights { over: 1e4, ..USUAL },
        1.0,
        Dice::new(anneal.cost().to_bits(), 0),
    );
    let schedule = Schedule {
        from: 0.02,
        to: 0.002,
        steps: 20,
        moves: MOVES,
        soft: 1.0,
    };
    anneal.run(schedule, || limit.goes_on());
    let spots = if is_settled(scene, &anneal.spots) {
        anneal.spots
    } else {
        settle(scene, &anneal.spots)?
    };
    let cost = score(scene, &spots);
    Some(Found { spots, cost })
}
