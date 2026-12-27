//! What is put on the paper in one piece: a part by itself, or a few that people always draw the same way.
//!
//! IEC 61082-1 asks that parts which work together are drawn together, and leaves the ways to those who draw. The
//! arrangements here are those of data sheets and application notes: capacitors that steady a supply in a row
//! between two rails (`rows`), and a crystal with its two capacitors below it (`crystal`). All other parts stand by
//! themselves (`single`), and find their neighbours through the wires. `flow` says which way round they read best.

mod crystal;
mod flow;
mod rows;
mod single;

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use crate::circuit::{Circuit, NetKind, Piece};
use crate::squares::{Area, Cell, Way};
use crate::symbols::Outline;

/// Parts that keep their places among each other, in every way to draw them.
#[derive(Clone, Debug)]
pub(super) struct Block {
    /// Places in [`Circuit::pieces`].
    pub pieces: Vec<usize>,
    pub variants: Vec<Variant>,
    /// Every net that it joins.
    pub nets: BTreeSet<usize>,
}

/// One way to draw a block, around a crossing that stands for its place.
#[derive(Clone, Debug, Default)]
pub(super) struct Variant {
    pub parts: Vec<(usize, Cell, Arc<Outline>)>,
    pub wires: Vec<(usize, Vec<Cell>)>,
    /// Where a wire joins a net of the block. All places of one joint are joined already.
    pub joints: Vec<Joint>,
    /// What it covers.
    pub solid: Vec<Area>,
    pub area: Option<Area>,
    /// The largest of what it covers, which tells soonest that it doesn't fit.
    pub largest: Option<Area>,
    /// How much worse it is than the best one.
    pub cost: i32,
}

#[derive(Clone, Debug)]
pub(super) struct Joint {
    pub net: usize,
    pub places: Vec<(Cell, Way)>,
}

impl Variant {
    /// Adds a part, with its pins as places to join.
    fn add(&mut self, circuit: &Circuit, piece: usize, at: Cell, outline: &Arc<Outline>) {
        self.solid.extend(outline.solid.iter().map(|area| area.moved(at)));
        let mut joints: Vec<Joint> = Vec::new();
        for (pin, place) in std::iter::zip(&circuit.pieces[piece].pins, &outline.pins) {
            let (Some(net), Some(cell)) = (pin.net, place.cell) else {
                continue;
            };
            let is_there = |j: &Joint| j.net == net && j.places[0].0 == cell + at;
            if !joints.iter().any(is_there) {
                let places = vec![(cell + at, place.way)];
                joints.push(Joint { net, places });
            }
        }
        self.joints.extend(joints);
        self.parts.push((piece, at, outline.clone()));
    }

    /// Takes the joints of these places out, as something in the block joins them already.
    fn close(&mut self, cells: &[Cell]) {
        self.joints.retain(|joint| !cells.contains(&joint.places[0].0));
    }

    fn finished(mut self) -> Self {
        let wires = self.wires.iter().flat_map(|wire| wire.1.iter().copied());
        let around = Area::around(wires.chain(self.parts.iter().map(|part| part.1)));
        let around = self
            .parts
            .iter()
            .fold(around, |all, (_, at, outline)| all.union(outline.area().moved(*at)));
        self.largest = self
            .solid
            .iter()
            .copied()
            .max_by_key(|area| area.size().x * area.size().y);
        self.area = Some(self.solid.iter().fold(around, |all, area| all.union(*area)));
        self
    }

    pub fn area(&self) -> Area {
        self.area.unwrap_or(Area::EMPTY)
    }
}

impl Block {
    fn new(circuit: &Circuit, pieces: Vec<usize>, variants: Vec<Variant>) -> Self {
        let pins = pieces.iter().flat_map(|&n| &circuit.pieces[n].pins);
        Self {
            nets: pins.filter_map(|pin| pin.net).collect(),
            variants: variants.into_iter().map(Variant::finished).collect(),
            pieces,
        }
    }

    /// Runs of variants with their joints in the same places, which differ in their texts alone.
    pub fn alike(&self) -> impl Iterator<Item = Range<usize>> {
        let is_alike = |a: &Variant, b: &Variant| {
            let places = |v: &Variant| v.joints.iter().flat_map(|j| j.places.clone()).collect::<Vec<_>>();
            places(a) == places(b)
        };
        let runs = self.variants.chunk_by(is_alike);
        runs.scan(0, |start, run| {
            *start += run.len();
            Some(*start - run.len()..*start)
        })
    }
}

/// All pieces of a circuit in blocks, each with others of its own group only.
pub(super) fn blocks(circuit: &Circuit) -> Vec<Block> {
    let mut is_taken = vec![false; circuit.pieces.len()];
    let mut all = Vec::new();
    for pieces in crystal::find(circuit) {
        pieces.iter().for_each(|&n| is_taken[n] = true);
        all.push(crystal::block(circuit, pieces));
    }
    for pieces in rows::find(circuit, &is_taken) {
        pieces.iter().for_each(|&n| is_taken[n] = true);
        all.push(rows::block(circuit, pieces));
    }
    let rest = (0..circuit.pieces.len()).filter(|&n| !is_taken[n]);
    all.extend(rest.map(|n| Block::new(circuit, vec![n], single::variants(circuit, n))));
    all.sort_by_key(|block| block.pieces.iter().min().copied());
    flow::weigh(circuit, &mut all);
    all
}

/// The two nets of a capacitor from anything to ground, the ground last.
fn to_ground(circuit: &Circuit, piece: &Piece) -> Option<(usize, usize)> {
    if letters(piece) != "C" || piece.pins.len() != 2 {
        return None;
    }
    let (a, b) = (piece.pins[0].net?, piece.pins[1].net?);
    let is_ground = |net: usize| circuit.nets[net].kind == NetKind::Ground;
    match (is_ground(a), is_ground(b)) {
        (false, true) => Some((a, b)),
        (true, false) => Some((b, a)),
        _ => None,
    }
}

/// The letters of a reference, which say what a part is (IEEE 315, clause 22, and ASME Y14.44).
pub(super) fn letters(piece: &Piece) -> &str {
    let end = piece.reference.find(|c: char| !c.is_ascii_alphabetic());
    &piece.reference[..end.unwrap_or(piece.reference.len())]
}
