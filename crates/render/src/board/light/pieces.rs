//! Tracks, pads and vias as pieces of copper that light goes along.

use ecad_model::*;

use crate::{
    board::{Item, Scene, items::solids},
    geometry::{self, Solid},
};

/// Copper that light goes along: one place for a pad or via, two for the ends of a track.
pub(super) struct Piece {
    pub item: Item,
    pub solids: Vec<Solid>,
    pub copper: u32,
    /// Where its places start in the list of all.
    pub first: usize,
    pub length: f64,
}

/// All pieces of some nets, and the places on them.
#[derive(Default)]
pub(super) struct Pieces {
    pub all: Vec<Piece>,
    pub places: Vec<Point>,
}

impl Pieces {
    /// All copper of some nets.
    pub fn new(scene: &Scene, nets: &[NetId]) -> Self {
        let mut out = Self::default();
        let copper = nets.iter().filter(|n| **n != NetId::NONE);
        for &item in copper.filter_map(|n| scene.copper.get(n.0 as usize)).flatten() {
            let (at, length) = ends(&scene.board, item);
            out.all.push(Piece {
                item,
                solids: solids(&scene.board, item),
                copper: scene.copper_of(item),
                first: out.places.len(),
                length,
            });
            out.places.extend(at);
        }
        out
    }

    /// The piece a place is on.
    pub fn owner(&self, place: usize) -> usize {
        self.all.partition_point(|p| p.first <= place) - 1
    }

    /// The piece nearest to a place, and how far that is.
    pub fn nearest(&self, at: Point) -> Option<(f64, &Piece)> {
        let all = self.all.iter().map(|p| (p.miss(at), p));
        all.min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Where light starts when nothing was clicked: the first pad, or anything.
    pub fn first(&self) -> Option<Point> {
        let pad = self.all.iter().find(|p| matches!(p.item, Item::Pad(..)));
        pad.or(self.all.first()).map(|p| self.places[p.first])
    }
}

impl Piece {
    /// Whether it is a straight track.
    pub fn is_track(&self) -> bool {
        matches!(self.item, Item::Track(_))
    }

    /// From a place on this copper to each of its own places.
    pub fn steps(&self, places: &[Point], from: Point) -> Vec<(usize, u64)> {
        if !self.is_track() {
            return vec![(self.first, from.distance(places[self.first]) as u64)];
        }
        let t = match self.solids.as_slice() {
            [Solid::Line { a, b, .. }] => geometry::along(from, *a, *b),
            _ => {
                let (a, b) = (from.distance(places[self.first]), from.distance(places[self.first + 1]));
                if a + b == 0.0 { 0.0 } else { a / (a + b) }
            }
        };
        vec![
            (self.first, (t * self.length) as u64),
            (self.first + 1, ((1.0 - t) * self.length) as u64),
        ]
    }

    /// How far a place is from its copper.
    pub fn miss(&self, p: Point) -> f64 {
        self.solids.iter().map(|s| s.distance(p)).fold(f64::MAX, f64::min)
    }
}

/// The places on an item, and how long it is.
fn ends(board: &Board, item: Item) -> (Vec<Point>, f64) {
    match item {
        Item::Track(i) => match board.tracks[i as usize].shape {
            TrackShape::Line { start, end } => (vec![start, end], start.distance(end)),
            TrackShape::Arc(a) => (vec![a.start, a.end], a.length()),
        },
        Item::Via(i) => (vec![board.vias[i as usize].at], 0.0),
        Item::Pad(i, k) => {
            let f = &board.footprints[i as usize];
            (vec![geometry::pad_centre(&f.pads[k as usize], &f.place)], 0.0)
        }
        _ => (vec![], 0.0),
    }
}
