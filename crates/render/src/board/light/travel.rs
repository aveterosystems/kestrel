//! The ways light can go, from piece to piece and over filled areas, and how far it is to everything.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

use ecad_model::*;
use rayon::prelude::*;

use super::{
    areas::Areas,
    pieces::{Piece, Pieces},
};
use crate::board::{Item, Scene, items::net, layers::copper_mask};

/// Copper this close counts as touching.
const NEAR: f64 = 1000.0;
const NEVER: u64 = u64::MAX;

/// Ways between the places on all pieces, numbered as they are listed, and then the squares of the areas.
pub(super) struct Ways<'a> {
    pieces: &'a Pieces,
    areas: Option<&'a Areas>,
    /// From each place, where to and how far.
    next: Vec<Vec<(usize, u64)>>,
    /// The same from squares to places.
    leave: HashMap<usize, Vec<(usize, u64)>>,
}

/// How far light has to come to each place and square.
pub(super) struct Reach {
    far: Vec<u64>,
    start: Point,
    /// The furthest of them all.
    pub whole: f64,
}

impl Reach {
    /// As a share of the furthest. Copper that nothing joins yet lights as if the light flew there.
    pub fn share(&self, id: usize, at: Point) -> f64 {
        match self.far[id] {
            NEVER => (self.start.distance(at) / self.whole).min(1.0),
            far => far as f64 / self.whole,
        }
    }
}

impl<'a> Ways<'a> {
    /// Finds what each place joins.
    pub fn new(scene: &Scene, pieces: &'a Pieces, areas: Option<&'a Areas>) -> Self {
        let mut out = Self {
            pieces,
            areas,
            next: vec![vec![]; pieces.places.len()],
            leave: HashMap::new(),
        };
        out.join_pieces(scene);
        if let Some(areas) = areas {
            out.join_areas(scene, areas);
        }
        out
    }

    fn join(&mut self, a: usize, b: usize, far: u64) {
        self.next[a].push((b, far));
        self.next[b].push((a, far));
    }

    /// Joins pieces where one ends inside another, and both ends of each track.
    fn join_pieces(&mut self, scene: &Scene) {
        let Pieces { all, places } = self.pieces;
        let by_item: HashMap<Item, usize> = all.iter().enumerate().map(|(i, p)| (p.item, i)).collect();
        let touches = |a: &Piece, b: &Piece, at: Point| {
            a.copper & b.copper != 0 && net(&scene.board, a.item) == net(&scene.board, b.item) && a.miss(at) <= NEAR
        };
        let joints: Vec<(usize, usize, u64)> = (0..places.len())
            .into_par_iter()
            .flat_map_iter(|i| {
                let (at, me) = (places[i], self.pieces.owner(i));
                let around = Rect::around([at]).grown(NEAR as Nm);
                let near = scene.index.near(&around).filter_map(|e| by_item.get(&e.item).copied());
                let hits = near.filter(|&k| k != me && touches(&all[k], &all[me], at));
                hits.flat_map(|k| all[k].steps(places, at))
                    .map(move |(to, far)| (i, to, far))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (a, b, far) in joints {
            self.join(a, b, far);
        }
        for p in all.iter().filter(|p| p.is_track()) {
            self.join(p.first, p.first + 1, p.length as u64);
        }
    }

    /// Joins every place to the squares of copper it stands on.
    fn join_areas(&mut self, scene: &Scene, areas: &Areas) {
        let f = &areas.field;
        let bit = |&l: &LayerId| copper_mask(&scene.board, [l].into_iter().collect());
        let bits: Vec<u32> = f.layers.iter().map(bit).collect();
        for (i, &at) in self.pieces.places.iter().enumerate() {
            let piece = &self.pieces.all[self.pieces.owner(i)];
            // Spokes reach into a pad, so any copper under it will do. A track joins only at its end.
            let area = if piece.is_track() {
                Rect::around([at])
            } else {
                piece.solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
            };
            let (lo, hi) = (f.cell(area.min), f.cell(area.max));
            let rows = lo[1].max(0)..=hi[1].min(f.size[1] - 1);
            let cells = rows.flat_map(|y| (lo[0].max(0)..=hi[0].min(f.size[0] - 1)).map(move |x| [x, y]));
            for [x, y] in cells {
                let layers = (0..bits.len()).filter(|&l| bits[l] & piece.copper != 0);
                for id in layers.filter_map(|l| f.id(l, [x, y])).filter(|&id| areas.filled[id]) {
                    let far = at.distance(f.middle(x, y)) as u64;
                    self.leave.entry(id).or_default().push((i, far));
                    self.next[i].push((self.pieces.places.len() + id, far));
                }
            }
        }
    }

    /// Where light starts: on a piece, else in an area, else on the nearest piece.
    fn starts(&self, from: Point) -> Vec<(usize, u64)> {
        let hit = self.pieces.nearest(from);
        if hit.as_ref().is_none_or(|h| h.0 > NEAR)
            && let Some(id) = self.areas.and_then(|a| a.at(from))
        {
            return vec![(self.pieces.places.len() + id, 0)];
        }
        hit.map_or(vec![], |(_, piece)| piece.steps(&self.pieces.places, from))
    }

    /// Dijkstra over the pieces and the squares together.
    pub fn reach(&self, from: Point) -> Reach {
        let places = self.next.len();
        let mut far = vec![NEVER; places + self.areas.map_or(0, |a| a.filled.len())];
        let mut todo = BinaryHeap::new();
        let reach = |todo: &mut BinaryHeap<_>, far: &mut [u64], to: usize, d: u64| {
            if d < far[to] {
                far[to] = d;
                todo.push(Reverse((d, to)));
            }
        };
        for (to, d) in self.starts(from) {
            reach(&mut todo, &mut far, to, d);
        }
        while let Some(Reverse((d, at))) = todo.pop() {
            if d > far[at] {
                continue;
            }
            if at < places {
                let next = self.next[at].iter();
                next.for_each(|&(to, step)| reach(&mut todo, &mut far, to, d + step));
            } else if let Some(areas) = self.areas {
                let id = at - places;
                let leave = self.leave.get(&id).into_iter().flatten();
                leave.for_each(|&(to, step)| reach(&mut todo, &mut far, to, d + step));
                areas
                    .beside(id)
                    .for_each(|(to, step)| reach(&mut todo, &mut far, places + to, d + step));
            }
        }
        let whole = far.iter().filter(|d| **d != NEVER).max().copied().unwrap_or(0);
        Reach {
            far,
            start: from,
            whole: whole.max(1) as f64,
        }
    }
}
