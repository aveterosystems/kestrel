//! Places where the copper of a net is too narrow.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_connection_width.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::{NetId, Nm, Point, Rect};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, ItemId};

use super::super::polygon::{CURVE_ERROR, Rings};
use super::super::scene::Tile;
use super::net_copper::has_ring;
use super::{Finding, Kind, Limit, Scene, TOLERANCE};

/// Filled zones stay away from other things by this much more than they have to.
const EXTRA_OF_ZONES: Nm = 500;

/// What a neck may lack, as both its sides can be off by the error of a curve.
const LEEWAY: Nm = 2 * (TOLERANCE + CURVE_ERROR + EXTRA_OF_ZONES);

/// Copper narrower than this is worth looking at. Zero when no rule asks for a width.
pub(super) fn limit(scene: &Scene) -> Nm {
    (scene.rules.largest(Constraint::ConnectionWidth) - LEEWAY).max(0)
}

pub(super) fn find(scene: &Scene, tile: &Tile, net: NetId, rings: &Rings, out: &mut Vec<Finding>) {
    for (a, b) in Corners::new(rings).necks(limit(scene)) {
        let at = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        if tile.owns(at) {
            out.extend(neck(scene, tile, net, at, a.distance(b)));
        }
    }
}

/// The rules are asked about what makes the copper here.
fn neck(scene: &Scene, tile: &Tile, net: NetId, at: Point, width: f64) -> Option<Finding> {
    let reach = scene.rules.largest(Constraint::ConnectionWidth);
    let place = Outline::new(vec![Part::new(Core::Point(at), 0.0)]);
    let around = Rect::around([at]);
    let layer = scene.layer(tile.layer).near(&around, reach);
    let entries = layer.chain(scene.fills(tile.layer).near(&around, reach));
    let mut found: Vec<ItemId> = entries
        .filter(|entry| {
            let item = scene.item(entry.id);
            item.is_some_and(|item| item.net(scene.board) == Some(net) && has_ring(scene, item, tile))
                && entry.outline.nearest(&place, reach as f64).is_some()
        })
        .map(|entry| entry.id)
        .collect();
    found.sort_unstable_by_key(|id| (matches!(id, ItemId::Zone(_) | ItemId::FootprintZone(..)), *id));
    let first = scene.item(*found.first()?)?;
    let second = found.get(1).and_then(|&id| scene.item(id));
    let asked = scene
        .rules
        .ask(Constraint::ConnectionWidth, first, second, Some(tile.layer));
    (width < (asked.least() - LEEWAY) as f64).then(|| {
        let finding = Finding::new(Kind::ConnectionWidth, found, at)
            .on(tile.layer)
            .because(&asked);
        finding.measured(Limit::AtLeast(asked.least()), width)
    })
}

/// A corner of a ring, by the places of both in their lists.
type Corner = (usize, usize);

/// The corners of all rings, from left to right.
struct Corners<'a> {
    rings: &'a Rings,
    sorted: Vec<(Point, Corner)>,
}

/// Above zero when `c` is to the left of the way from `a` to `b`, where the copper is.
fn turn(a: Point, b: Point, c: Point) -> i128 {
    let (d, v) = (b - a, c - a);
    d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128
}

impl<'a> Corners<'a> {
    fn new(rings: &'a Rings) -> Self {
        let corners = rings.iter().enumerate();
        let corners = corners.flat_map(|(r, ring)| ring.iter().enumerate().map(move |(n, &p)| (p, (r, n))));
        let mut sorted: Vec<_> = corners.collect();
        sorted.sort_unstable_by_key(|(p, corner)| (p.x, p.y, *corner));
        Self { rings, sorted }
    }

    /// Two corners with copper narrower than `limit` between them, and more of it on both sides.
    fn necks(&self, limit: Nm) -> Vec<(Point, Point)> {
        let mut necks = Vec::new();
        // The corners next to a neck belong to it.
        let mut taken: HashSet<Corner> = HashSet::new();
        for &(at, corner) in &self.sorted {
            if taken.contains(&corner) || !self.is_hollow(corner) {
                continue;
            }
            if let Some((with, other)) = self.opposite(at, corner, limit).filter(|(_, o)| !taken.contains(o)) {
                for corner in [corner, other] {
                    taken.extend([corner, self.beside(corner, 1), self.beside(corner, -1)]);
                }
                necks.push((at, with));
            }
        }
        necks
    }

    /// The nearest corner across copper.
    fn opposite(&self, at: Point, corner: Corner, limit: Nm) -> Option<(Point, Corner)> {
        let first = self.sorted.partition_point(|(p, _)| p.x <= at.x - limit);
        let near = self.sorted[first..].iter().take_while(|(p, _)| p.x < at.x + limit);
        let near = near.filter(|(p, _)| (p.y - at.y).abs() < limit && *p != at && at.distance(*p) < limit as f64);
        let mut near: Vec<_> = near.copied().collect();
        near.sort_by(|a, b| at.distance(a.0).total_cmp(&at.distance(b.0)));
        near.into_iter().find(|&(_, other)| {
            ![1, -1].iter().any(|&step| self.beside(corner, step) == other)
                && self.sees(other, at)
                && self.is_wider_beyond(other, corner, limit)
                && self.is_wider_beyond(corner, other, limit)
        })
    }

    fn at(&self, (ring, n): Corner) -> Point {
        self.rings[ring][n]
    }

    fn beside(&self, (ring, n): Corner, step: isize) -> Corner {
        let count = self.rings[ring].len() as isize;
        (ring, (n as isize + step).rem_euclid(count) as usize)
    }

    /// Whether there is more copper than half a turn around a corner.
    fn is_hollow(&self, corner: Corner) -> bool {
        let [before, after] = [-1, 1].map(|step| self.at(self.beside(corner, step)));
        turn(before, self.at(corner), after) < 0
    }

    /// Whether the way from a corner to `p` starts in copper.
    fn sees(&self, corner: Corner, p: Point) -> bool {
        let at = self.at(corner);
        let [before, after] = [-1, 1].map(|step| self.at(self.beside(corner, step)));
        let (left_of_last, left_of_next) = (turn(before, at, p) > 0, turn(at, after, p) > 0);
        match self.is_hollow(corner) {
            true => left_of_last || left_of_next,
            false => left_of_last && left_of_next,
        }
    }

    /// Whether the ring goes further than `limit` in both directions on both ways from one corner to
    /// the other. If it does not, the narrow place is only the end of something narrow.
    fn is_wider_beyond(&self, from: Corner, to: Corner, limit: Nm) -> bool {
        if from.0 != to.0 {
            return true;
        }
        let (start, goal) = (self.at(from), self.at(to));
        [1, -1].into_iter().all(|step| {
            let (mut wide, mut high) = (false, false);
            let mut corner = self.beside(from, step);
            while self.at(corner) != goal && corner != from && !(wide && high) {
                let p = self.at(corner);
                wide |= (p.x - start.x).abs() > limit;
                high |= (p.y - start.y).abs() > limit;
                corner = self.beside(corner, step);
            }
            corner == from || (wide && high)
        })
    }
}
