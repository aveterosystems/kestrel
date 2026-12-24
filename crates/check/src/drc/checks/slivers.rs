//! Copper that ends in a thin point, which may come off when the board is made.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_sliver_checker.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Point};

use super::super::polygon::Rings;
use super::super::scene::Tile;
use super::{Finding, Kind};

/// Corners sharper than this are slivers, in degrees.
const SHARP: f64 = 20.0;

/// A point is no sliver until its sides are this far apart.
const WIDTH: f64 = 80_000.0;

/// Shorter sides have no direction worth speaking of.
const SHORT: Nm = 800;

pub(super) fn find(tile: &Tile, rings: &Rings, out: &mut Vec<Finding>) {
    for ring in rings {
        let corners = without_short_sides(ring);
        // Triangles and boxes are meant as they are. What the window cuts through may be larger.
        let window = tile.window().grown(-1);
        if corners.len() <= 5 && corners.iter().all(|&p| window.contains(p)) {
            continue;
        }
        let count = corners.len();
        for (n, &at) in corners.iter().enumerate().filter(|(_, at)| tile.owns(**at)) {
            let (before, after) = (corners[(n + count - 1) % count], corners[(n + 1) % count]);
            // A side that the window cuts goes on beyond it.
            let is_wide = before.distance(after) > WIDTH || !window.contains(before) || !window.contains(after);
            if is_wide && is_sharp(before, at, after) {
                out.push(Finding::new(Kind::CopperSliver, [], at).on(tile.layer));
            }
        }
    }
}

fn without_short_sides(ring: &[Point]) -> Vec<Point> {
    let mut corners: Vec<Point> = Vec::with_capacity(ring.len());
    let is_far = |a: Point, b: Point| (a.x - b.x).abs() >= SHORT || (a.y - b.y).abs() >= SHORT;
    for &p in ring {
        if corners.last().is_none_or(|&last| is_far(last, p)) {
            corners.push(p);
        }
    }
    while corners.len() > 1 && !is_far(corners[0], corners[corners.len() - 1]) {
        corners.pop();
    }
    corners
}

fn is_sharp(before: Point, at: Point, after: Point) -> bool {
    let (a, b) = (before - at, after - at);
    let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
    // Copper is to the left of every side, so a corner of copper turns left.
    let turn = bx * ay - by * ax;
    let angle = turn.atan2(ax * bx + ay * by).to_degrees();
    // Sides that run back over each other have no copper between them.
    (0.02..SHARP).contains(&angle)
}
