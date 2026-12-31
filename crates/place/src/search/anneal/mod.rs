//! Simulated annealing on the exact measures: S. Kirkpatrick, C. D. Gelatt and M. P. Vecchi, "Optimization by
//! simulated annealing", Science 220, 1983. As in TimberWolf (C. Sechen and A. Sangiovanni-Vincentelli, IEEE Journal
//! of Solid-State Circuits 20(2), 1985) bodies may overlap at a price that rises, and are moved less far as it cools.
//!
//! - `moves`: what is tried
//! - `blocks`: the moves of a whole block
//! - `lining`: the moves that make rows
//! - `attempt`: taking a move or leaving it
//! - `near`: what bodies next to each other cost
//! - `crossing`: lines that cross
//! - `boxes`: finding what is close by

mod attempt;
mod blocks;
mod boxes;
mod crossing;
mod lining;
mod moves;
mod near;

use ecad_model::{Nm, Point, Rect};

use crate::scene::{Kind, Link, Scene, Spot, Want, half_round, moved};
use crate::search::dice::Dice;
use boxes::Boxes;
use crossing::Lines;
pub(crate) use crossing::{Line, crossings};

/// What everything costs, in millimetres of wire.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Weights {
    /// A millimetre of overlap.
    pub over: f64,
    pub crossing: f64,
    /// A millimetre less than the channel between two bodies, for each track that has to get out there.
    pub channel: f64,
    /// A millimetre less than the room right at the pins of a body with many.
    pub pins: f64,
    /// Nothing left between two bodies of the most room they could have. It falls with the square of what is there.
    pub room: f64,
    /// The same for two that are not in one block.
    pub apart: f64,
    /// A millimetre into a body that is drawn past its courtyard.
    pub drawn: f64,
    /// A millimetre on a text of the silkscreen.
    pub text: f64,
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
    channels: Vec<Nm>,
    /// How far others keep from the pins of a body with many.
    at_pins: Nm,
    /// Bodies further apart than this cost nothing.
    reach: Nm,
    /// Small parts are to be in rows.
    is_small: Vec<bool>,
    /// Bodies of one size, which look best in a row, have one number.
    sizes: Vec<usize>,
    wire_cost: Vec<f64>,
    want_cost: Vec<f64>,
    links: Vec<Link>,
    lines: Lines,
    /// By body.
    links_of: Vec<Vec<u32>>,
    dice: Dice,
    /// How far a body is moved at most.
    window: f64,
    /// The finest grid that a body is on.
    finest: f64,
}

/// Parts up to this size on both sides are small.
const SMALL: Nm = 6_000_000;

/// What a missed limit counts for when layouts are compared, in millimetres for each unit of its weight. On boards of
/// 80 to 200 parts this met more of the needs than none did, for wires 2 % longer; see `docs/PLACEMENT.md`.
pub(crate) const MISSED: f64 = 30.0;

/// What it counts for during the search. At the full price for all, wires were 2.5 % longer. Only the edge and firm areas have it:
/// otherwise a part leaves them for shorter wires, and every layout that is compared misses it.
pub(crate) fn price_of_missing(want: &Want) -> f64 {
    match want.kind {
        Kind::Edge { .. } | Kind::Within { firm: true, .. } => MISSED,
        _ => 1.0,
    }
}

impl<'a> Anneal<'a> {
    /// `tracks` is how much of the room for tracks bodies leave: 1 for all of it.
    pub fn new(scene: &'a Scene, spots: Vec<Spot>, weights: Weights, tracks: f64, dice: Dice) -> Self {
        let small = |r: &Rect| (r.max.x - r.min.x).max(r.max.y - r.min.y) <= SMALL;
        let bounds = scene.ground.bounds;
        let channels = near::channels(scene, tracks);
        let at_pins = (near::AT_PINS as f64 * tracks) as Nm;
        let mut anneal = Self {
            boxes: Default::default(),
            coarse: Default::default(),
            reach: near::reach(scene, &channels, at_pins),
            channels,
            at_pins,
            is_small: scene
                .bodies
                .iter()
                .map(|b| small(&b.poses[0].whole[0].union(b.poses[0].whole[1])))
                .collect(),
            sizes: near::sizes(scene),
            wire_cost: Vec::new(),
            want_cost: Vec::new(),
            links: Vec::new(),
            lines: Lines::default(),
            links_of: Vec::new(),
            window: (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y) as f64 / 2.0,
            finest: scene.grids.iter().copied().min().unwrap_or(1) as f64,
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
        let count = schedule.moves * self.scene.movable.len().max(self.scene.fewest);
        for step in 0..schedule.steps {
            if !goes_on() {
                break;
            }
            let done = step as f64 / (schedule.steps.max(2) - 1) as f64;
            let heat = schedule.from * (schedule.to / schedule.from).powf(done);
            self.weights.over = price * schedule.soft.powf(1.0 - done);
            let taken = (0..count).filter(|_| self.attempt(heat)).count();
            // As J. Lam and J.-M. Delosme found best, about 44 % of the moves are to be taken: "Performance of a new
            // annealing schedule", Design Automation Conference, 1988.
            let share = taken as f64 / count.max(1) as f64;
            self.window = (self.window * (1.0 + share - 0.44)).clamp(2.0 * self.finest, 1e9);
            self.join_anew();
        }
        self.weights.over = price;
    }

    fn put(&mut self, body: usize, spot: Spot) {
        self.spots[body] = spot;
        for side in 0..2 {
            self.boxes[side][body] = self.box_of(body, side);
            self.coarse[side].set(body, &self.boxes[side][body]);
        }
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
        let off = want.off(self.scene, &self.spots);
        let missed = if want.is_missed(self.scene, &self.spots) {
            price_of_missing(want)
        } else {
            0.0
        };
        self.weights.wish * want.weight * (off + missed)
    }

    /// Draws the lines of every net anew, as which pins are closest has changed.
    fn join_anew(&mut self) {
        self.links = self.scene.links(&self.spots);
        let line = |link| Line::of(self.scene, link, &self.spots);
        self.lines = Lines::new(self.links.iter().map(line).collect());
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
        let near: f64 = (0..self.spots.len()).map(|body| self.near(body, |_| false)).sum();
        // Each pair was counted from both.
        near / 2.0
            + self.wire_cost.iter().sum::<f64>()
            + self.want_cost.iter().sum::<f64>()
            + self.weights.crossing * self.lines.crossings() as f64
    }

    pub fn zz_why2(&self, names: &[&str]) -> String {
        self.zz_pairs(names)
    }
    /// zz: what a layout costs, part by part
    pub fn zz_why(&self, names: &[&str]) -> String {
        let near: f64 = (0..self.spots.len())
            .map(|body| self.near(body, |_| false))
            .sum::<f64>()
            / 2.0;
        let mut wants: Vec<(f64, String)> = Vec::new();
        for (n, want) in self.scene.wants.iter().enumerate() {
            let who: Vec<&str> = want
                .bodies()
                .iter()
                .filter_map(|&b| names.get(b as usize).copied())
                .collect();
            let kind = match want.kind {
                Kind::Near { .. } => "near",
                Kind::Loop(_) => "loop",
                Kind::Together(_) => "together",
                _ => "other",
            };
            wants.push((
                self.want_cost[n],
                format!("{kind} {}", if who.len() > 4 { "..".into() } else { who.join("+") }),
            ));
        }
        wants.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut nears: Vec<(f64, &str)> = (0..self.spots.len())
            .map(|b| (self.near(b, |_| false), names[b]))
            .collect();
        nears.sort_by(|a, b| b.0.total_cmp(&a.0));
        format!(
            "near {near:.1} wires {:.1} wants {:.1} crossings {} x {:.1} | {} | near: {}",
            self.wire_cost.iter().sum::<f64>(),
            self.want_cost.iter().sum::<f64>(),
            self.lines.crossings(),
            self.weights.crossing,
            wants
                .iter()
                .take(12)
                .map(|(c, w)| format!("{w} {c:.1}"))
                .collect::<Vec<_>>()
                .join(", "),
            nears
                .iter()
                .take(10)
                .map(|(c, w)| format!("{w} {c:.1}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    fn middle_of(&self, body: usize) -> Point {
        crate::scene::middle(&self.scene.around(body, self.spots[body]))
    }
}
