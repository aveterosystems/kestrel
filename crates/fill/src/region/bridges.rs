//! Joining corners that almost touch.
//!
//! Shrinking copper by half its smallest width parts it at every neck that is only just wide
//! enough. A line of no width across the gap grows back to a neck of the smallest width.
//!
//! Ported from `connect_nearby_polys` in KiCad's `pcbnew/zone_filler.cpp`, with an exact search
//! for neighbours in place of its sort along a curve. KiCad goes on from the far corner to the next
//! one, without going back first, and so cuts off a corner where the next side is long.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;

use ecad_model::{Nm, Point};

use super::Region;

/// A corner of a region: its ring, and its place there.
type Spot = (usize, usize);

/// The corners of a region by the square of a grid they lie in.
struct Corners<'a> {
    region: &'a Region,
    cell: Nm,
    cells: HashMap<(Nm, Nm), Vec<Spot>>,
}

fn turn(a: Point, b: Point, c: Point) -> f64 {
    let (u, v) = (b - a, c - b);
    u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64
}

impl<'a> Corners<'a> {
    fn new(region: &'a Region, cell: Nm) -> Self {
        let mut cells: HashMap<_, Vec<Spot>> = HashMap::new();
        for (r, ring) in region.rings.iter().enumerate() {
            for (n, p) in ring.iter().enumerate() {
                let place = (p.x.div_euclid(cell), p.y.div_euclid(cell));
                cells.entry(place).or_default().push((r, n));
            }
        }
        Self { region, cell, cells }
    }

    fn at(&self, (ring, n): Spot) -> Point {
        self.region.rings[ring][n]
    }

    /// The corner some steps further round the same ring.
    fn step(&self, (ring, n): Spot, by: isize) -> Spot {
        let count = self.region.rings[ring].len() as isize;
        (ring, (n as isize + by).rem_euclid(count) as usize)
    }

    fn turn_at(&self, spot: Spot) -> f64 {
        turn(self.at(self.step(spot, -1)), self.at(spot), self.at(self.step(spot, 1)))
    }

    /// Whether the copper sticks out here, with no dent of its own ring in the way.
    fn sticks_out(&self, spot: Spot) -> bool {
        if self.turn_at(spot) <= 0.0 {
            return false;
        }
        let [a, b, c] = [-1, 0, 1].map(|by| self.at(self.step(spot, by)));
        let inside = |p: Point| turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0;
        let ring = &self.region.rings[spot.0];
        !ring
            .iter()
            .enumerate()
            .any(|(n, &p)| p != a && p != b && p != c && inside(p) && self.turn_at((spot.0, n)) <= 0.0)
    }

    /// Whether the copper itself already joins two corners, as there is no dent between them on one of the ways round.
    fn are_at_one_end(&self, spot: Spot, other: Spot) -> bool {
        let count = self.region.rings[spot.0].len() as isize;
        [1, -1].into_iter().any(|by| {
            let mut way = (1..count).map(|n| self.step(spot, n * by));
            way.find(|&corner| corner == other || self.turn_at(corner) < 0.0) == Some(other)
        })
    }

    /// The nearest corner closer than `reach` where copper sticks out.
    fn nearest(&self, spot: Spot, reach: Nm) -> Option<Spot> {
        let p = self.at(spot);
        let (x, y) = (p.x.div_euclid(self.cell), p.y.div_euclid(self.cell));
        let cells = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
        let mut near: Vec<(f64, Spot)> = cells
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .map(|&other| (p.distance(self.at(other)), other))
            .filter(|&(d, _)| d > 0.0 && d < reach as f64)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter()
            .map(|(_, other)| other)
            .find(|&other| self.sticks_out(other))
    }
}

impl Region {
    /// The same copper, with a line of no width between corners closer than `reach`.
    pub fn bridged(&self, reach: Nm) -> Self {
        let corners = Corners::new(self, reach.max(1));
        let mut used: Vec<Vec<bool>> = self.rings.iter().map(|r| vec![false; r.len()]).collect();
        let mut bridges: HashMap<Spot, Point> = HashMap::new();
        for (r, ring) in self.rings.iter().enumerate() {
            for n in 0..ring.len() {
                let spot = (r, n);
                if used[r][n] || corners.turn_at(spot) <= 0.0 {
                    continue;
                }
                let Some(other) = corners.nearest(spot, reach).filter(|_| corners.sticks_out(spot)) else {
                    continue;
                };
                used[r][n] = true;
                if used[other.0][other.1] {
                    continue;
                }
                // Such a line would only leave the end uneven, as every corner on it is made round by itself.
                if !corners.are_at_one_end(spot, other) {
                    bridges.insert(spot, corners.at(other));
                }
                // One bridge is enough in one place.
                for middle in [spot, other] {
                    for (r, n) in (-2..=2).map(|by| corners.step(middle, by)) {
                        used[r][n] = true;
                    }
                }
            }
        }
        let mut joined = self.clone();
        for ((r, n), to) in sorted_backwards(bridges) {
            let from = self.rings[r][n];
            // There and back again, so that the sides beside it stay where they are.
            joined.rings[r].splice(n + 1..n + 1, [to, from]);
        }
        joined
    }
}

/// The last place first, so that an insertion does not move the places still to come.
fn sorted_backwards(bridges: HashMap<Spot, Point>) -> Vec<(Spot, Point)> {
    let mut bridges: Vec<_> = bridges.into_iter().collect();
    bridges.sort_by_key(|&(spot, _)| std::cmp::Reverse(spot));
    bridges
}
