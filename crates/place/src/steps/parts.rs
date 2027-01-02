//! Starts many times from other settings on all cores, and keeps the best few that differ.
//!
//! Which settings suit a board is not known before, so they are drawn by chance, as random search finds good ones
//! sooner than a grid does: J. Bergstra and Y. Bengio, "Random search for hyper-parameter optimization", Journal of
//! Machine Learning Research 13, 2012. The better part goes on and the rest is dropped, as in successive halving:
//! K. Jamieson and A. Talwalkar, AISTATS 2016.

use std::ops::Range;
use std::time::Instant;

use ecad_model::{Nm, Point, to_mm};
use rayon::prelude::*;

use crate::measure::score;
use crate::request::Progress;
use crate::scene::{Scene, Spot};
use crate::search::anneal::{Anneal, Schedule, Weights};
use crate::search::dice::Dice;
use crate::search::global::{Settings, global};
use crate::steps::overlaps::{is_settled, settle};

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
/// How many wires a part has on usual boards, ones that are poured left out.
const OF_A_PART: f64 = 2.5;
/// The most heat for a start that is good already.
const PLANNED: f64 = 0.05;

/// The layouts that were found, the best first. Most tries begin from one of `starts` if there are any. Each is given to
/// `tell` as soon as there is one.
pub(crate) fn tries(
    scene: &Scene,
    seed: u64,
    count: usize,
    starts: &[Vec<Spot>],
    limit: &Limit,
    tell: impl Fn(&Found) + Sync,
) -> Vec<Found> {
    let count = count.max(1);
    let kept = kept(count);
    let one = |n: u64| {
        // When the time is up at once there is still one layout, if a rough one.
        if limit.progress.is_stopped() || n > 0 && !limit.goes_on() {
            return None;
        }
        let start = starts.get(n as usize % (starts.len() + starts.len() / 3).max(1));
        let found = first_round(scene, start, n % TIGHT == TIGHT - 1, Dice::new(seed, n), limit);
        found.iter().for_each(&tell);
        limit.progress.step();
        found
    };
    let some = |which: Range<u64>| -> Vec<Found> { which.into_par_iter().filter_map(one).collect() };
    let few = FEW.min(count as u64);
    let mut first = some(0..few);
    if first.is_empty() {
        return first;
    }
    first.extend(some(few..count as u64));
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

/// Where so many tries find no room for everything, more of them don't either.
const FEW: u64 = 8;
/// One in so many tries leaves no room for tracks, as on a full board the parts may not fit otherwise.
const TIGHT: u64 = 4;

fn kept(count: usize) -> usize {
    count.div_ceil(4)
}

/// How many steps of the progress so many tries are.
pub(crate) fn steps(count: usize) -> usize {
    let count = count.max(1);
    count + kept(count)
}

fn in_order(found: &mut [Found]) {
    found.sort_by(|a, b| a.cost.total_cmp(&b.cost));
}

fn first_round(
    scene: &Scene,
    start: Option<&Vec<Spot>>,
    is_tight: bool,
    mut dice: Dice,
    limit: &Limit,
) -> Option<Found> {
    let weights = Weights {
        crossing: scene.weights.crossing * dice.between(0.3, 2.0),
        ..scene.weights
    };
    // Half of the room between two bodies is round each.
    let spare = to_mm(scene.spare.inside()) / 2.0;
    let settings = Settings {
        crossing: weights.crossing,
        halo: dice.between(0.0, 0.5).max(spare * dice.between(0.5, 1.0)),
    };
    // Some designs come out better from anywhere than from where the pull of the wires leads.
    let spots = if let Some(start) = start {
        start.clone()
    } else if dice.below(4) == 0 {
        scattered(scene, &mut dice)
    } else {
        global(scene, settings, &mut dice, || limit.goes_on())
    };
    // Between only bettering the start and nearly forgetting it.
    let heat = if start.is_some() {
        dice.between(0.0, PLANNED)
    } else {
        dice.unit()
    };
    let schedule = Schedule {
        from: 0.7 * 15f64.powf(heat) * scale(scene),
        to: 0.03 * scale(scene),
        steps: FIRST_STEPS,
        moves: MOVES,
        soft: 0.3 * 0.03f64.powf(heat),
    };
    let tracks = dice.between(0.5, 1.5) * if is_tight { 0.0 } else { 1.0 };
    let mut anneal = Anneal::new(scene, spots, weights, tracks, dice);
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
            at: scene.on_grid(body, bounds.min + by),
            turn: dice.below(scene.bodies[body].poses.len()) as u8,
        };
    }
    spots
}

fn second_round(scene: &Scene, found: &Found, dice: Dice, limit: &Limit) -> Option<Found> {
    let mut anneal = Anneal::new(scene, found.spots.clone(), scene.weights, 1.0, dice);
    let schedule = Schedule {
        from: 0.7 * scale(scene),
        to: 0.02 * scale(scene),
        steps: STEPS,
        moves: MOVES * 2,
        soft: 0.3,
    };
    anneal.run(schedule, || limit.goes_on());
    finished(scene, anneal, limit)
}

/// How much more there is to a move than on a board of single parts, as a block has many wires. They need more heat to
/// get past each other: S. White, "Concepts of scale in simulated annealing", ICCD 1984.
fn scale(scene: &Scene) -> f64 {
    let wires = |&b: &usize| {
        scene.wires_of[b]
            .iter()
            .filter(|&&n| !scene.wires[n as usize].is_poured)
            .count()
    };
    let each = scene.movable.iter().map(wires).sum::<usize>() as f64 / scene.movable.len().max(1) as f64;
    (each / OF_A_PART).max(1.0)
}

/// Takes the last overlaps out and makes the best of what is left, without making new ones.
fn finished(scene: &Scene, mut anneal: Anneal, limit: &Limit) -> Option<Found> {
    anneal.spots = settle(scene, &anneal.spots)?;
    let settled = anneal.spots.clone();
    let mut anneal = Anneal::new(
        scene,
        settled,
        Weights {
            over: 1e4,
            ..scene.weights
        },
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
