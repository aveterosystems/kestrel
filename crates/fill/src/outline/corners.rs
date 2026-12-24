//! Boxes and trapezoids with sharp, round or cut corners, grown by a clearance.
//!
//! Ported from `CornerListToPolygon`, `TransformTrapezoidToPolygon` and
//! `TransformRoundChamferedRectToPolygon` in KiCad's
//! `libs/kimath/src/convert_basic_shapes_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::f64::consts::TAU;

use ecad_model::{Nm, Point};

use super::curve::{overshoot, segments};
use super::{Ring, TOLERANCE};

/// A box about its own middle, before it is turned and moved.
pub(crate) struct BoxShape {
    pub size: (Nm, Nm),
    /// Of the corners that are not cut.
    pub radius: Nm,
    /// How much is cut off each corner, top left first and then clockwise.
    pub cuts: [Nm; 4],
}

/// A corner of an outline, and how round it is.
#[derive(Clone, Copy)]
struct Corner {
    at: (f64, f64),
    radius: f64,
}

pub(crate) fn grown_box(shape: &BoxShape, grow: Nm) -> Ring {
    let (w, h) = ((shape.size.0 / 2) as f64, (shape.size.1 / 2) as f64);
    // For each corner: where it is, then which way its two sides lead, the one before it first.
    let places = [
        ((-w, -h), (0.0, 1.0), (1.0, 0.0)),
        ((w, -h), (-1.0, 0.0), (0.0, 1.0)),
        ((w, h), (0.0, -1.0), (-1.0, 0.0)),
        ((-w, h), (1.0, 0.0), (0.0, -1.0)),
    ];
    let mut corners = Vec::with_capacity(8);
    for ((at, before, after), cut) in places.into_iter().zip(shape.cuts) {
        if cut <= 0 {
            corners.push(Corner {
                at,
                radius: shape.radius as f64,
            });
            continue;
        }
        let cut = cut as f64;
        corners.extend([before, after].map(|way| Corner {
            at: (at.0 + way.0 * cut, at.1 + way.1 * cut),
            radius: 0.0,
        }));
    }
    rounded(corners, grow as f64)
}

/// `delta` is how much longer one side is than the other, in x and y.
pub(crate) fn grown_trapezoid(size: (Nm, Nm), delta: Point, grow: Nm) -> Ring {
    let (w, h) = ((size.0 / 2) as f64, (size.1 / 2) as f64);
    let (dx, dy) = ((delta.x / 2) as f64, (delta.y / 2) as f64);
    // As KiCad has it: the left side is taller for a positive x, and the bottom wider for a positive y.
    let places = [
        (-w + dy, -h - dx),
        (w - dy, -h + dx),
        (w + dy, h - dx),
        (-w - dy, h + dx),
    ];
    rounded(places.map(|at| Corner { at, radius: 0.0 }).to_vec(), grow as f64)
}

/// The outline of corners that turn clockwise on screen, after it has grown by `grow`.
fn rounded(mut corners: Vec<Corner>, grow: f64) -> Ring {
    // Cuts that meet in the middle of a side leave two corners in one place.
    corners.dedup_by_key(|c| c.at);
    while corners.len() > 1 && corners.first().map(|c| c.at) == corners.last().map(|c| c.at) {
        corners.pop();
    }
    let count = corners.len();
    let mut ring = Ring::new();
    for n in 0..count {
        let (before, here, after) = (corners[(n + count - 1) % count], corners[n], corners[(n + 1) % count]);
        add_corner(&mut ring, before.at, here, after.at, grow);
    }
    ring
}

fn way(from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let length = x.hypot(y).max(1.0);
    (x / length, y / length)
}

fn add_corner(ring: &mut Ring, before: (f64, f64), corner: Corner, after: (f64, f64), grow: f64) {
    let radius = corner.radius + grow;
    if radius <= 0.0 {
        return ring.push(super::point(corner.at.0, corner.at.1));
    }
    let (incoming, outgoing) = (way(before, corner.at), way(corner.at, after));
    let turn = (incoming.0 * outgoing.0 + incoming.1 * outgoing.1)
        .clamp(-1.0, 1.0)
        .acos();
    let half = (turn / 2.0).tan();
    // The middle of the round corner. The grown corner has the same one.
    let inwards = (-incoming.1, incoming.0);
    let centre = (
        corner.at.0 - incoming.0 * corner.radius * half + inwards.0 * corner.radius,
        corner.at.1 - incoming.1 * corner.radius * half + inwards.1 * corner.radius,
    );
    let count = segments(radius, TOLERANCE).max(16);
    let step = TAU / count as f64;
    let reach = radius + overshoot(radius, count);
    // `along` runs with the side before the corner, and `out` away from the middle.
    let place = |along: f64, out: f64| {
        super::point(
            centre.0 + incoming.0 * along - inwards.0 * out,
            centre.1 + incoming.1 * along - inwards.1 * out,
        )
    };
    // The points are spread evenly about the middle of the turn. Those outside a side are left out.
    let left = turn.rem_euclid(step);
    let first = if left == 0.0 { step } else { (step + left) / 2.0 };
    let points = ((turn - first) / step).ceil().max(0.0) as usize;
    let skipped = (0..points).find(|&n| reach * (first + n as f64 * step).cos() < radius);
    let Some(skipped) = skipped.filter(|s| points > 2 * s) else {
        return ring.push(place(radius * half, radius));
    };
    let angle = |n: usize| first + n as f64 * step;
    // Where the line between the last point outside the side and the first inside crosses it.
    let (last, next) = (skipped.checked_sub(1).map_or(0.0, angle), angle(skipped));
    let share = (last.cos() - radius / reach) / (last.cos() - next.cos());
    let start = reach * (last.sin() + share * (next.sin() - last.sin()));
    ring.push(place(start, radius));
    ring.extend((skipped..points - skipped).map(|n| place(reach * angle(n).sin(), reach * angle(n).cos())));
    // The same place on the side after the corner.
    let (sin, cos) = turn.sin_cos();
    ring.push(place(radius * sin - start * cos, radius * cos + start * sin));
}
