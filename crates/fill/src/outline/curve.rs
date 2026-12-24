//! How finely a curve is cut into lines, and whole circles.
//!
//! Ported from KiCad's `libs/kimath/src/geometry/geometry_utils.cpp` and
//! `libs/kimath/src/convert_basic_shapes_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::f64::consts::{PI, TAU};

use ecad_model::{Nm, Point};

use super::{Ring, TOLERANCE, point};

/// The fewest lines a circle is made of, however small.
const FEWEST: f64 = 8.0;

/// How many lines stand in for a turn of `angle` radians, each at most `tolerance` off the curve.
pub(crate) fn segments_of_turn(radius: f64, angle: f64, tolerance: Nm) -> usize {
    let relative = tolerance.max(1) as f64 / radius.max(1.0);
    let step = (2.0 * (1.0 - relative).max(-1.0).acos()).min(TAU / FEWEST);
    ((angle.abs() / step).round() as usize).max(2)
}

/// The same for a whole circle.
pub(crate) fn segments(radius: f64, tolerance: Nm) -> usize {
    segments_of_turn(radius, TAU, tolerance)
}

/// How much further out the corners must lie for the middles of the lines to touch the circle.
pub(super) fn overshoot(radius: f64, segments: usize) -> f64 {
    (radius * (1.0 / (PI / segments.max(3) as f64).cos() - 1.0)).round()
}

/// A multiple of eight, so that lines at 45 degrees meet the curve cleanly.
pub(super) fn even_segments(radius: f64, fewest: usize) -> usize {
    segments(radius, TOLERANCE).max(fewest).next_multiple_of(8)
}

fn around(centre: Point, radius: f64, count: usize) -> Ring {
    let step = TAU / count as f64;
    let corner = |n: usize| (n as f64 + 0.5) * step;
    (0..count)
        .map(|n| corner(n).sin_cos())
        .map(|(sin, cos)| centre + point(radius * cos, -radius * sin))
        .collect()
}

/// A circle, flattened from outside, of at least `fewest` lines.
pub(crate) fn circle(centre: Point, radius: f64, fewest: usize) -> Ring {
    let count = even_segments(radius, fewest);
    around(centre, radius + overshoot(radius, count), count)
}

/// A circle, flattened from inside. The inner edge of a ring is one.
pub(crate) fn circle_inside(centre: Point, radius: f64) -> Ring {
    around(centre, radius, even_segments(radius, 0))
}
