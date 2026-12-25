//! Plated holes, which join the copper of several layers.
//!
//! `ring` ties the copper around a hole to it.

mod ring;

use std::f64::consts::{PI, TAU};
use std::ops::Range;

use ecad_model::{Board, Footprint, Machining, NetId, Pad, PadKind, PadShape, Point};

use crate::copper;
use crate::mesh::Xy;
use crate::stack::Stack;

pub(crate) use ring::ring_ties;

/// A plated hole that joins layers.
pub(crate) struct Hole {
    pub net: NetId,
    pub at: Point,
    /// The two ends of the middle line of a slot, relative to `at`. Both zero for a round hole.
    pub slot: Point,
    pub drill: f64,
    /// Copper around it that belongs to its own pad, on the layer where that is narrowest.
    pub ring: f64,
    pub layers: Range<usize>,
    pub via: bool,
    /// Layers it touches, and its value there.
    pub nodes: Vec<(usize, usize)>,
}

impl Hole {
    pub(crate) fn middle(&self) -> Xy {
        [self.at.x as f64, self.at.y as f64]
    }

    /// The cross-section of its plating in square metres. The drill is the finished hole, as in
    /// KiCad, so the plating sits outside it.
    pub(crate) fn section(&self, plating: f64) -> f64 {
        let around = PI * (self.drill * 1e-9 + plating) + 4.0 * self.slot.distance(Point::ZERO) * 1e-9;
        around * plating
    }

    /// Where the copper of a layer is tied to it, and how far out that is.
    pub(crate) fn circle(&self) -> f64 {
        let r = self.drill / 2.0;
        // Tying further out than the wall needs far fewer squares. The ring between is all copper,
        // so its resistance is known exactly.
        if self.ring > r * 1.2 {
            r + 0.7 * (self.ring - r)
        } else {
            r * 1.02
        }
    }

    fn points(&self, radius: f64, n: usize) -> Vec<(Xy, f64)> {
        let length = 2.0 * self.slot.distance(Point::ZERO);
        let around = TAU * radius;
        let n = (n as f64 * (1.0 + 2.0 * length / around)).ceil() as usize;
        let dir = (self.slot.y as f64).atan2(self.slot.x as f64);
        let one = |i: usize| {
            let mut s = (i as f64 + 0.5) / n as f64 * (around + 2.0 * length);
            let (sign, half) = if s < around / 2.0 + length {
                (1.0, 0.0)
            } else {
                (-1.0, PI)
            };
            if sign < 0.0 {
                s -= around / 2.0 + length;
            }
            // Around one end, then along one side.
            let (a, back) = if s < around / 2.0 {
                (s / radius, 0.0)
            } else {
                (PI, s - around / 2.0)
            };
            let turn = dir - PI / 2.0 + half + a;
            let along = sign * (length / 2.0 - back);
            [
                self.at.x as f64 + radius * turn.cos() + along * dir.cos(),
                self.at.y as f64 + radius * turn.sin() + along * dir.sin(),
            ]
        };
        (0..n).map(|i| (one(i), 1.0 / n as f64)).collect()
    }
}

/// The holes on the nets that are wanted.
pub(crate) fn holes(board: &Board, stack: &Stack, wanted: impl Fn(NetId) -> bool) -> Vec<Hole> {
    let mut out = Vec::new();
    for v in board.vias.iter().filter(|v| wanted(v.net) && v.drill > 0) {
        out.push(Hole {
            net: v.net,
            at: v.at,
            slot: Point::ZERO,
            drill: v.drill as f64,
            ring: v.sizes().map(|(_, size)| size).min().unwrap_or(v.size) as f64 / 2.0,
            layers: left(board, stack, &v.machining, stack.span(v.span.0, v.span.1)),
            via: true,
            nodes: vec![],
        });
    }
    for fp in board.footprints.iter() {
        for p in fp.pads.iter().filter(|p| p.kind == PadKind::Through && wanted(p.net)) {
            if let Some(mut h) = pad_hole(fp, p, stack) {
                h.layers = left(board, stack, &p.machining, h.layers);
                out.push(h);
            }
        }
    }
    out
}

/// The layers between which machining leaves the wall of a hole. It takes that away from the outside.
fn left(board: &Board, stack: &Stack, machining: &Option<Box<Machining>>, layers: Range<usize>) -> Range<usize> {
    let has_wall = |i: &usize| board.milled(machining.as_deref(), stack.copper[*i].id).is_none();
    let first = layers.clone().find(has_wall).unwrap_or(layers.end);
    first..layers.rev().find(has_wall).map_or(first, |last| last + 1)
}

fn pad_hole(fp: &Footprint, p: &Pad, stack: &Stack) -> Option<Hole> {
    let (w, h) = p.drill?;
    let short = w.min(h);
    if short <= 0 {
        return None;
    }
    let ring_of = |p: &Pad| match p.shape {
        PadShape::Custom { .. } => 0.0,
        _ => p.size.0.min(p.size.1) as f64 / 2.0 - p.offset.distance(Point::ZERO),
    };
    let ring = p.looks(p.layers).map(|(_, p)| ring_of(&p)).fold(ring_of(p), f64::min);
    Some(Hole {
        net: p.net,
        at: copper::pad_centre(fp, p),
        slot: Point::new((w - short) / 2, (h - short) / 2).rotated(p.angle),
        drill: short as f64,
        ring: if w == h { ring } else { 0.0 },
        layers: 0..stack.copper.len(),
        via: false,
        nodes: vec![],
    })
}
