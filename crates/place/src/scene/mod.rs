//! A board as the placer sees it: bodies, what joins them, what is wished of them, and where they may be.
//!
//! - `staying`: which parts move, and which move together
//! - `body`: what a part takes on each side, for each way it can be turned
//! - `taken`: what one part keeps for itself on each side
//! - `cover`: areas of any shape as a few boxes
//! - `grid`: what the places of each body are multiples of
//! - `ground`: where bodies may be
//! - `wires`: which pins have to be joined, and the lines that join them
//! - `wants`: how far off each wish is
//! - `lanes`: the ways of differential pairs, which others leave free
//! - `one_area`: the pads of a supply so that one piece of copper can join them
//! - `ranks`: parts of one kind in straight lines
//! - `channels`: the room that the tracks of each body need beside it
//! - `ways_out`: the room in front of the pins of a chip that only what serves them may take
//! - `spare`: the room that is left over, shared out between the bodies
//! - `strict`: nets that keep further apart than courtyards see to
//! - `printed`: marks and texts on the silkscreen that a part must not hide
//!
//! Lengths are whole nanometres here too, so two bodies touch or they do not.

mod body;
mod channels;
mod cover;
mod grid;
mod ground;
mod lanes;
mod one_area;
mod printed;
mod ranks;
mod spare;
mod staying;
mod strict;
mod taken;
mod wants;
mod ways_out;
mod wires;

use std::collections::HashMap;

use ecad_model::*;
use ecad_rules::{BoardEdge, Constraint, Item, Rules};

use crate::measure::{MODULE, Tracks, USUAL};
use crate::request::Request;
use crate::search::anneal::Weights;
use crate::steps::circuits::COMPACT;
use crate::wish::{Need, Wish};
pub(crate) use body::{Body, Pose, Spot, area, moved};
use channels::Channels;
pub(crate) use ground::{Ground, SIDES, overlap};
pub(crate) use spare::{ROOM_FOR_NAMES, Spare};
pub(crate) use staying::{Unit, units};
pub use staying::{is_connector, is_hole};
use strict::Strict;
pub(crate) use taken::without_courtyard;
use wants::Places;
pub(crate) use wants::{Kind, Want, middle, reach, way};
pub(crate) use ways_out::DEPTH as WAY_OUT;
use ways_out::WaysOut;
pub(crate) use wires::{Link, PinAt, Wire, half_round};

pub(crate) struct Scene {
    pub bodies: Vec<Body>,
    pub movable: Vec<usize>,
    pub wires: Vec<Wire>,
    /// By body, the wires and the wants it is in.
    pub wires_of: Vec<Vec<u32>>,
    pub wants: Vec<Want>,
    pub wants_of: Vec<Vec<u32>>,
    /// The bodies of each block that move, for blocks with several of them.
    pub blocks: Vec<Vec<usize>>,
    pub ground: Ground,
    /// By body, what its places are multiples of.
    pub grids: Vec<Nm>,
    pub tracks: Tracks,
    /// How far bodies keep apart. Courtyards that touch are a fault too, so it is never 0.
    gap: Nm,
    /// Pairs of bodies that keep another distance.
    gaps: HashMap<(u32, u32), Nm>,
    /// The bodies that are drawn past their courtyards.
    pub drawn_past: Vec<usize>,
    /// The bodies that texts are to stand beside.
    pub with_texts: Vec<usize>,
    pub strict: Strict,
    pub spare: Spare,
    pub channels: Channels,
    pub ways_out: WaysOut,
    pub weights: Weights,
    /// As many moves are made for fewer bodies than this, as they are quick and each has as many places to go.
    pub fewest: usize,
}

impl Scene {
    /// The units of a board where they are now. `ground` is `None` when they are laid out by themselves.
    pub fn new(request: &Request, rules: &Rules, units: &[Unit], edge: Option<BoardEdge>) -> Self {
        let board = rules.board();
        let is_fixed_turn = |part: &u32| {
            let turned = |wish: &Wish| matches!(wish.need, Need::Turned { part: p, .. } if p == *part);
            request.wishes.iter().any(turned)
        };
        let body = |unit: &Unit| {
            let turns = unit.turns && !unit.parts.iter().any(is_fixed_turn);
            let shape = |rules: &Rules| Body::new(rules, &unit.parts, unit.moves, turns);
            let mut body = shape(rules);
            unit.shapes.iter().for_each(|rules| body.or(shape(rules)));
            body
        };
        let mut bodies: Vec<Body> = units.iter().map(body).collect();
        let places = Places::of(&bodies);
        let wishes = request.wishes.iter().enumerate();
        let mut wants: Vec<Want> = wishes.filter_map(|(n, wish)| places.want(n, wish, &bodies)).collect();
        wants.extend(
            (0..)
                .zip(&bodies)
                .filter_map(|(n, body)| Want::compact(n, body, COMPACT)),
        );
        for want in &wants {
            if let Kind::Edge { body, faces, overhang } = want.kind {
                bodies[body as usize].hang_over(faces, overhang);
            }
        }
        for wish in &request.wishes {
            if let Need::Free { part, faces, depth } = wish.need
                && let Some(body) = bodies
                    .iter_mut()
                    .find(|body| body.parts.iter().any(|(p, _)| *p == part))
            {
                body.keep_free(board, part, faces, depth);
            }
        }
        let poured = wires::poured(board);
        let wires = wires::wires(&bodies, board.nets.len(), |net| poured.contains(&net));
        let moving = units
            .iter()
            .filter(|u| u.moves)
            .flat_map(|u| u.parts.iter().copied())
            .collect();
        let blocks = wants.iter().filter_map(|want| match &want.kind {
            Kind::Block(own) => Some(own.iter().map(|&b| b as usize).filter(|&b| bodies[b].moves).collect()),
            _ => None,
        });
        let blocks: Vec<Vec<usize>> = blocks.filter(|own: &Vec<usize>| own.len() > 1).collect();
        let mut scene = Self {
            blocks,
            movable: (0..bodies.len()).filter(|&b| bodies[b].moves).collect(),
            wires_of: lists(
                bodies.len(),
                wires.iter().map(|w| w.pins.iter().map(|pin| pin.0).collect()),
            ),
            wants_of: lists(bodies.len(), wants.iter().map(Want::bodies)),
            ground: match edge {
                Some(edge) => Ground::new(rules, edge, &moving),
                None => Ground::open(room_for(&bodies)),
            },
            grids: grid::grids(bodies.len(), &wants, request.grid.max(1)),
            tracks: Tracks::on(board),
            gap: request.spacing.max(1),
            gaps: HashMap::new(),
            spare: Spare::default(),
            channels: Channels::default(),
            ways_out: WaysOut::of(board, &bodies),
            weights: USUAL,
            fewest: 100,
            drawn_past: (0..bodies.len())
                .filter(|&b| bodies[b].poses[0].drawn.iter().any(|drawn| !drawn.is_empty()))
                .collect(),
            with_texts: (0..bodies.len())
                .filter(|&b| bodies[b].poses[0].texts.iter().any(|texts| !texts.is_empty()))
                .collect(),
            strict: Strict::of(rules),
            bodies,
            wires,
            wants,
        };
        scene.ask_for_gaps(rules, request.spacing.max(0));
        scene.spare = Spare::of(&scene);
        scene.channels = Channels::of(&scene);
        scene
    }

    /// The parts of a module by themselves, which keep only a little room between them.
    pub fn of_module(request: &Request, rules: &Rules, units: &[Unit]) -> Self {
        let mut scene = Self::new(request, rules, units, None);
        scene.spare = Spare::in_module(&scene);
        scene.weights = MODULE;
        scene.fewest = 20;
        scene
    }

    /// The area on a side that what stays leaves free, in square nanometres.
    fn free(&self, side: usize) -> f64 {
        let starts = self.starts();
        let staying = self.bodies.iter().zip(&starts).filter(|(body, _)| !body.moves);
        let taken: Vec<Rect> = staying
            .flat_map(|(body, spot)| body.poses[0].boxes[side].iter().map(|r| moved(r, spot.at)))
            .collect();
        self.ground.free_area(side, &taken)
    }

    /// Only the project's own rules have parts keep apart.
    fn ask_for_gaps(&mut self, rules: &Rules, spacing: Nm) {
        if !rules.has_custom(Constraint::CourtyardClearance) {
            return;
        }
        let board = rules.board();
        let layer = board.copper().next();
        let first = |b: usize| Item::Footprint(&board.footprints[self.bodies[b].parts[0].0 as usize]);
        for &a in &self.movable {
            for b in (0..self.bodies.len()).filter(|&b| b != a) {
                let asked = rules
                    .ask(Constraint::CourtyardClearance, first(a), Some(first(b)), layer)
                    .least();
                if asked != 0 {
                    // Below zero they may overlap by so much.
                    let gap = (asked + spacing).max(if asked < 0 { Nm::MIN } else { 1 });
                    self.gaps.insert((a as u32, b as u32), gap);
                    self.gaps.insert((b as u32, a as u32), gap);
                }
            }
        }
    }

    /// How far two bodies keep apart.
    pub fn gap(&self, a: usize, b: usize) -> Nm {
        if self.gaps.is_empty() {
            return self.gap;
        }
        self.gaps.get(&(a as u32, b as u32)).copied().unwrap_or(self.gap)
    }

    pub fn largest_gap(&self) -> Nm {
        self.gaps.values().copied().fold(self.gap, Nm::max)
    }

    /// Where the bodies are at first.
    pub fn starts(&self) -> Vec<Spot> {
        self.bodies.iter().map(|body| body.start).collect()
    }

    pub fn pose(&self, body: usize, spot: Spot) -> &Pose {
        &self.bodies[body].poses[spot.turn as usize]
    }

    /// Where a pin is.
    pub fn pin(&self, (body, pin): PinAt, spots: &[Spot]) -> Point {
        let spot = spots[body as usize];
        self.pose(body as usize, spot).pins[pin as usize] + spot.at
    }

    /// Where the track of a pin is once it is out of its chip.
    pub fn end(&self, (body, pin): PinAt, spots: &[Spot]) -> Point {
        let spot = spots[body as usize];
        self.pose(body as usize, spot).ends[pin as usize] + spot.at
    }

    /// The box round the courtyards and pads of a body on both sides.
    pub fn around(&self, body: usize, spot: Spot) -> Rect {
        moved(&self.pose(body, spot).yard, spot.at)
    }

    /// The closest place on the grid of a body.
    pub fn on_grid(&self, body: usize, p: Point) -> Point {
        let grid = self.grids[body];
        let snap = |v: Nm| (v + grid / 2).div_euclid(grid) * grid;
        Point::new(snap(p.x), snap(p.y))
    }

    /// Whether a body may be somewhere, whatever else is there.
    pub fn is_on_board(&self, body: usize, spot: Spot) -> bool {
        let pose = self.pose(body, spot);
        pose.on_board.iter().all(|r| self.ground.holds(&moved(r, spot.at)))
            && (0..2).all(|side| {
                let walls = &self.ground.walls[side];
                !pose.boxes[side]
                    .iter()
                    .any(|r| walls.iter().any(|wall| overlap(wall, &moved(r, spot.at))))
                    && !pose.pads[side]
                        .iter()
                        .zip(&self.bodies[body].pad_nets[side])
                        .any(|(r, net)| self.ground.has_copper_under(side, &moved(r, spot.at), *net))
            })
    }

    /// Whether two bodies are too close to each other.
    pub fn collide(&self, a: usize, spot_a: Spot, b: usize, spot_b: Spot) -> bool {
        let gap = self.gap(a, b);
        let (one, other) = (self.pose(a, spot_a), self.pose(b, spot_b));
        let (body_a, body_b) = ((&self.bodies[a], spot_a), (&self.bodies[b], spot_b));
        (0..2).any(|side| {
            if self.strict.short(body_a, body_b, side) > 0 {
                return true;
            }
            let near = |x: &Rect, y: &Rect| overlap(&moved(x, spot_a.at).grown(gap), &moved(y, spot_b.at));
            !one.whole[side].is_empty()
                && !other.whole[side].is_empty()
                && near(&one.whole[side], &other.whole[side])
                && one.boxes[side]
                    .iter()
                    .any(|x| other.boxes[side].iter().any(|y| near(x, y)))
        })
    }

    /// Whether a body can be at a spot with the others in `among` where they are.
    pub fn fits(&self, body: usize, spot: Spot, spots: &[Spot], among: impl Iterator<Item = usize>) -> bool {
        self.is_on_board(body, spot)
            && !among
                .into_iter()
                .any(|other| other != body && self.collide(body, spot, other, spots[other]))
    }
}

/// How far two boxes are apart in the direction where that is most. Below zero they overlap by so much.
pub(crate) fn separation(a: &Rect, b: &Rect) -> Nm {
    let across = (b.min.x - a.max.x).max(a.min.x - b.max.x);
    let down = (b.min.y - a.max.y).max(a.min.y - b.max.y);
    across.max(down)
}

/// A square with twice the room that some bodies need.
fn room_for(bodies: &[Body]) -> Rect {
    let side = (2.0 * bodies.iter().map(|body| body.area).sum::<f64>()).sqrt() as Nm;
    let longest = bodies
        .iter()
        .map(|body| body.poses[0].whole[0].union(body.poses[0].whole[1]));
    let longest = longest
        .map(|r| (r.max.x - r.min.x).max(r.max.y - r.min.y))
        .max()
        .unwrap_or(0);
    Rect::around([Point::ZERO]).grown(side.max(longest * 2) / 2)
}

/// For each body the places of the lists it is in.
fn lists(count: usize, of: impl Iterator<Item = Vec<u32>>) -> Vec<Vec<u32>> {
    let mut lists = vec![Vec::new(); count];
    for (n, bodies) in (0..).zip(of) {
        for body in bodies {
            let list: &mut Vec<u32> = &mut lists[body as usize];
            if list.last() != Some(&n) {
                list.push(n);
            }
        }
    }
    lists
}
