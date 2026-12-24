//! The ways light can go along wires and pins, and how far it is to each place.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

use ecad_model::*;

use crate::geometry;

/// The places light goes through and the ways between them.
#[derive(Default)]
pub struct Paths {
    at: HashMap<Point, usize>,
    pub places: Vec<Point>,
    next: Vec<Vec<(usize, u64)>>,
}

impl Paths {
    /// The number of a place, which is added if it is new.
    pub fn place(&mut self, p: Point) -> usize {
        *self.at.entry(p).or_insert_with(|| {
            self.places.push(p);
            self.next.push(vec![]);
            self.places.len() - 1
        })
    }

    /// Lets light go straight from one place to another, both ways.
    pub fn join(&mut self, a: usize, b: usize) {
        let d = self.places[a].distance(self.places[b]) as u64;
        self.next[a].push((b, d));
        self.next[b].push((a, d));
    }

    /// Joins the places along each line, and gives the pieces it falls into, each with the number of its line.
    pub fn join_along(&mut self, lines: &[(Point, Point)]) -> Vec<(usize, Point, Point)> {
        // By x, so that only places beside a line are looked at.
        let mut order: Vec<(Point, usize)> = self.places.iter().copied().zip(0..).collect();
        order.sort_unstable_by_key(|o| (o.0.x, o.0.y));
        let mut pieces = vec![];
        for (line, &(a, b)) in lines.iter().enumerate() {
            let from = order.partition_point(|o| o.0.x < a.x.min(b.x) - 1);
            let beside = order[from..].iter().take_while(|o| o.0.x <= a.x.max(b.x) + 1);
            let mut on: Vec<_> = beside
                .filter(|o| geometry::line_distance(o.0, a, b) <= 1.0)
                .map(|o| (a.distance(o.0), o.1))
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            for pair in on.windows(2) {
                let (from, to) = (pair[0].1, pair[1].1);
                self.join(from, to);
                pieces.push((line, self.places[from], self.places[to]));
            }
        }
        pieces
    }

    /// How far each place is from the start along the ways. `None` where no way leads.
    fn far(&self, start: usize) -> Vec<Option<u64>> {
        let mut far = vec![None; self.places.len()];
        let mut todo = BinaryHeap::from([Reverse((0, start))]);
        while let Some(Reverse((d, i))) = todo.pop() {
            if far[i].is_some() {
                continue;
            }
            far[i] = Some(d);
            todo.extend(self.next[i].iter().map(|&(to, step)| Reverse((d + step, to))));
        }
        far
    }

    /// When light from a place gets to every other, as a share of the longest way: 65535 is the very end.
    pub fn arrivals(&self, start: Point) -> (HashMap<Point, u32>, f64) {
        let far = self.at.get(&start).map_or(vec![], |&s| self.far(s));
        let whole = far.iter().flatten().max().copied().unwrap_or(0).max(1) as f64;
        // What no wire on this sheet leads to lights as if the light flew there.
        let share = |(p, d): (&Point, &Option<u64>)| {
            let d = d.map_or_else(|| start.distance(*p), |d| d as f64);
            (*p, ((d / whole).min(1.0) * 65535.0) as u32)
        };
        (self.places.iter().zip(&far).map(share).collect(), whole)
    }
}
