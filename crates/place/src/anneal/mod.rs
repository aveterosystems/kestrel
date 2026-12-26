//! Simulated annealing on the exact measures: S. Kirkpatrick, C. D. Gelatt and M. P. Vecchi, "Optimization by
//! simulated annealing", Science 220, 1983. As in TimberWolf (C. Sechen and A. Sangiovanni-Vincentelli, IEEE Journal
//! of Solid-State Circuits 20(2), 1985) bodies may overlap at a price that rises, and are moved less far as it cools.
//!
//! - `moves`: what is tried
//! - `near`: what bodies next to each other cost
//! - `crossing`: lines that cross
//! - `boxes`: finding what is close by

mod boxes;
mod crossing;
mod moves;
mod near;

use ecad_model::{Nm, Point, Rect};

use crate::dice::Dice;
use crate::scene::{Link, Scene, Spot, half_round, moved};
use boxes::Boxes;
pub(crate) use crossing::{Line, crossings};

/// What everything costs, in millimetres of wire.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Weights {
    /// A millimetre of overlap.
    pub over: f64,
    pub crossing: f64,
    /// A millimetre less than the room for the tracks of a body.
    pub halo: f64,
    /// Two small or alike parts next to each other that are not in line.
    pub tidy: f64,
    /// What two alike parts side by side in a row save, for each millimetre of their shorter side.
    pub row: f64,
    /// For wishes of weight 1.
    pub wish: f64,
}

/// How long it goes on, and how hot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Schedule {
    /// The first and the last temperature, in millimetres.
    pub from: f64,
    pub to: f64,
    pub steps: usize,
    /// Moves of each body at each step.
    pub moves: usize,
    /// The price of an overlap at the start, as a share of that in the weights.
    pub soft: f64,
}

pub(crate) struct Anneal<'a> {
    scene: &'a Scene,
    pub weights: Weights,
    pub spots: Vec<Spot>,
    /// Round each body on each side.
    boxes: [Vec<Rect>; 2],
    coarse: [Boxes; 2],
    halo: Vec<Nm>,
    /// Bodies further apart than this cost nothing.
    reach: Nm,
    /// Small parts are to be in rows.
    is_small: Vec<bool>,
    /// Bodies of one size, which look best in a row, have one number.
    sizes: Vec<usize>,
    wire_cost: Vec<f64>,
    want_cost: Vec<f64>,
    links: Vec<Link>,
    lines: Vec<Line>,
    line_boxes: Boxes,
    /// By body.
    links_of: Vec<Vec<u32>>,
    dice: Dice,
    /// How far a body is moved at most.
    window: f64,
}

/// As many moves are made for fewer bodies than this, as they are quick and each has as many places to go.
const FEW: usize = 100;
/// Parts up to this size on both sides are small.
const SMALL: Nm = 6_000_000;

impl<'a> Anneal<'a> {
    pub fn new(scene: &'a Scene, spots: Vec<Spot>, weights: Weights, halo: f64, dice: Dice) -> Self {
        let small = |r: &Rect| (r.max.x - r.min.x).max(r.max.y - r.min.y) <= SMALL;
        let bounds = scene.ground.bounds;
        let halo = near::halos(scene, halo);
        let mut anneal = Self {
            boxes: Default::default(),
            coarse: Default::default(),
            reach: near::reach(scene, &halo),
            halo,
            is_small: scene
                .bodies
                .iter()
                .map(|b| small(&b.poses[0].whole[0].union(b.poses[0].whole[1])))
                .collect(),
            sizes: near::sizes(scene),
            wire_cost: Vec::new(),
            want_cost: Vec::new(),
            links: Vec::new(),
            lines: Vec::new(),
            line_boxes: Boxes::default(),
            links_of: Vec::new(),
            window: (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y) as f64 / 2.0,
            scene,
            weights,
            spots,
            dice,
        };
        for side in 0..2 {
            anneal.boxes[side] = (0..scene.bodies.len()).map(|b| anneal.box_of(b, side)).collect();
            anneal.coarse[side] = Boxes::new(anneal.boxes[side].iter().copied());
        }
        anneal.wire_cost = (0..scene.wires.len()).map(|n| anneal.wire(n)).collect();
        anneal.want_cost = (0..scene.wants.len()).map(|n| anneal.want(n)).collect();
        anneal.join_anew();
        anneal
    }

    /// Cools down. `goes_on` is asked at each step.
    pub fn run(&mut self, schedule: Schedule, mut goes_on: impl FnMut() -> bool) {
        let price = self.weights.over;
        let count = schedule.moves * self.scene.movable.len().max(FEW);
        for step in 0..schedule.steps {
            if !goes_on() {
                break;
            }
            let done = step as f64 / (schedule.steps.max(2) - 1) as f64;
            let heat = schedule.from * (schedule.to / schedule.from).powf(done);
            self.weights.over = price * schedule.soft.powf(1.0 - done);
            let taken = (0..count).filter(|_| self.try_move(heat)).count();
            // As J. Lam and J.-M. Delosme found best, about 44 % of the moves are to be taken: "Performance of a new
            // annealing schedule", Design Automation Conference, 1988.
            let share = taken as f64 / count.max(1) as f64;
            self.window = (self.window * (1.0 + share - 0.44)).clamp(2.0 * self.scene.grid as f64, 1e9);
            self.join_anew();
        }
        self.weights.over = price;
    }

    fn try_move(&mut self, heat: f64) -> bool {
        let Some(moves) = self.pick_move() else { return false };
        let moves = &moves.0[..moves.1];
        let limit = -heat * self.dice.unit().max(1e-12).ln();
        let except = |n: usize| if n == 1 { moves[0].0 } else { usize::MAX };
        let near = |all: &Self| (0..moves.len()).map(|n| all.near(moves[n].0, except(n))).sum::<f64>();
        let wires = self.union(moves, |scene, body| &scene.wires_of[body]);
        let wants = self.union(moves, |scene, body| &scene.wants_of[body]);
        let sum = |cost: &[f64], which: &[u32]| which.iter().map(|&n| cost[n as usize]).sum::<f64>();
        let mut before = near(self) + sum(&self.wire_cost, &wires) + sum(&self.want_cost, &wants);
        let old: [Spot; 2] = [self.spots[moves[0].0], self.spots[moves[moves.len() - 1].0]];
        for &(body, spot) in moves {
            self.put(body, spot);
        }
        let wire_cost: Vec<f64> = wires.iter().map(|&n| self.wire(n as usize)).collect();
        let want_cost: Vec<f64> = wants.iter().map(|&n| self.want(n as usize)).collect();
        let mut after = wire_cost.iter().sum::<f64>() + want_cost.iter().sum::<f64>();
        let mut links = Vec::new();
        let mut old_lines = Vec::new();
        let mut is_taken = false;
        // Lines are the slowest to count, so they come last and only where they can still decide.
        if after - before < limit + 50.0 * self.weights.crossing {
            after += near(self);
            links = self.links_of_all(moves);
            let few = links.len() as f64 * self.weights.crossing * 20.0;
            if after - before <= limit + few && self.weights.crossing > 0.0 && !links.is_empty() {
                let new: Vec<Line> = links
                    .iter()
                    .map(|&n| Line::of(self.scene, &self.links[n as usize], &self.spots))
                    .collect();
                before += self.weights.crossing * self.crossings_of(&links) as f64;
                for (&n, line) in links.iter().zip(new) {
                    old_lines.push(self.lines[n as usize]);
                    self.put_line(n, line);
                }
                after += self.weights.crossing * self.crossings_of(&links) as f64;
            }
            is_taken = after - before <= limit;
        }
        if is_taken {
            wires
                .iter()
                .zip(wire_cost)
                .for_each(|(&n, cost)| self.wire_cost[n as usize] = cost);
            wants
                .iter()
                .zip(want_cost)
                .for_each(|(&n, cost)| self.want_cost[n as usize] = cost);
        } else {
            (0..moves.len()).for_each(|n| self.put(moves[n].0, old[n]));
            links
                .iter()
                .zip(old_lines)
                .for_each(|(&n, line)| self.put_line(n, line));
        }
        is_taken
    }

    /// Everything that some lists of the moved bodies hold, each once.
    fn union(&self, moves: &[(usize, Spot)], list: impl Fn(&'a Scene, usize) -> &'a Vec<u32>) -> Vec<u32> {
        merged(moves.iter().map(|&(body, _)| list(self.scene, body)))
    }

    fn links_of_all(&self, moves: &[(usize, Spot)]) -> Vec<u32> {
        merged(moves.iter().map(|&(body, _)| &self.links_of[body]))
    }

    fn put(&mut self, body: usize, spot: Spot) {
        self.spots[body] = spot;
        for side in 0..2 {
            self.boxes[side][body] = self.box_of(body, side);
            self.coarse[side].set(body, &self.boxes[side][body]);
        }
    }

    fn put_line(&mut self, n: u32, line: Line) {
        self.lines[n as usize] = line;
        self.line_boxes.set(n as usize, &line.around());
    }

    fn box_of(&self, body: usize, side: usize) -> Rect {
        let spot = self.spots[body];
        moved(&self.scene.pose(body, spot).whole[side], spot.at)
    }

    /// Half the way round the pins of a net, the usual estimate of its length, in millimetres.
    fn wire(&self, wire: usize) -> f64 {
        let wire = &self.scene.wires[wire];
        if wire.is_poured {
            return 0.0;
        }
        half_round(wire.pins.iter().map(|&pin| self.scene.pin(pin, &self.spots))) * 1e-6
    }

    fn want(&self, want: usize) -> f64 {
        let want = &self.scene.wants[want];
        self.weights.wish * want.weight * want.off(self.scene, &self.spots)
    }

    /// Draws the lines of every net anew, as which pins are closest has changed.
    fn join_anew(&mut self) {
        self.links = self.scene.links(&self.spots);
        self.lines = self
            .links
            .iter()
            .map(|link| Line::of(self.scene, link, &self.spots))
            .collect();
        self.line_boxes = Boxes::new(self.lines.iter().map(Line::around));
        self.links_of = vec![Vec::new(); self.scene.bodies.len()];
        for (n, link) in (0..).zip(&self.links) {
            self.links_of[link.from.0 as usize].push(n);
            if link.to.0 != link.from.0 {
                self.links_of[link.to.0 as usize].push(n);
            }
        }
    }

    /// What it all costs.
    pub fn cost(&self) -> f64 {
        let near: f64 = (0..self.spots.len()).map(|body| self.near(body, usize::MAX)).sum();
        // Each pair was counted from both.
        near / 2.0
            + self.wire_cost.iter().sum::<f64>()
            + self.want_cost.iter().sum::<f64>()
            + self.weights.crossing * crossings(&self.lines) as f64
    }

    fn middle_of(&self, body: usize) -> Point {
        crate::scene::middle(&self.scene.around(body, self.spots[body]))
    }
}

/// Lists in order as one in order, each number once.
fn merged<'l>(lists: impl Iterator<Item = &'l Vec<u32>>) -> Vec<u32> {
    let mut all: Vec<u32> = Vec::new();
    for list in lists {
        all.extend(list);
    }
    all.sort_unstable();
    all.dedup();
    all
}
