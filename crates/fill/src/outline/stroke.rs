//! Lines and arcs drawn with a round pen.
//!
//! Ported from KiCad's `libs/kimath/src/convert_basic_shapes_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::f64::consts::{PI, TAU};

use ecad_model::{Arc3, Point, Sweep};

use super::curve::{even_segments, overshoot, segments_of_turn};
use super::{Ring, TOLERANCE, circle, point};

/// A line `radius` wide on either side, whose round ends have at least `fewest` lines to a circle.
///
/// Its sides are exact, and only the ends lie outside the real shape.
pub(crate) fn line_stroke(a: Point, b: Point, radius: f64, fewest: usize) -> Ring {
    let along = b - a;
    let length = (along.x as f64).hypot(along.y as f64);
    if length == 0.0 {
        return circle(a, radius, fewest);
    }
    let (ux, uy) = (along.x as f64 / length, along.y as f64 / length);
    let count = even_segments(radius, fewest);
    let reach = radius + overshoot(radius, count);
    let step = TAU / count as f64;
    let end = |centre: Point, way: f64| {
        (0..count / 2).map(move |n| {
            let (sin, cos) = ((n as f64 + 0.5) * step - PI / 2.0).sin_cos();
            let (x, y) = (way * reach * cos, way * (reach * sin).clamp(-radius, radius));
            centre + point(x * ux - y * uy, x * uy + y * ux)
        })
    };
    end(b, 1.0).chain(end(a, -1.0)).collect()
}

/// Which side of a curve its flattened line may stray to.
#[derive(Clone, Copy, PartialEq)]
enum Stray {
    Out,
    In,
}

/// Adds the points of an arc about `(cx, cy)`.
fn add_arc(ring: &mut Ring, (cx, cy): (f64, f64), radius: f64, from: f64, by: f64, stray: Stray) {
    let count = if radius >= TOLERANCE as f64 {
        segments_of_turn(radius, by, TOLERANCE) + 1
    } else {
        2
    };
    let at = |angle: f64, radius: f64| point(cx + radius * angle.cos(), cy + radius * angle.sin());
    let step = by / count as f64;
    if stray == Stray::In {
        ring.extend((0..=count).map(|n| at(from + step * n as f64, radius)));
        return;
    }
    let whole = (count as f64 * TAU / by.abs()).round() as usize;
    let outer = radius + overshoot(radius, whole);
    ring.push(at(from, radius));
    ring.extend((0..count).map(|n| at(from + step * (n as f64 + 0.5), outer)));
    ring.push(at(from + by, radius));
}

/// An arc `radius` wide on either side, with round ends.
///
/// It touches itself where the ends of a full turn meet.
pub(crate) fn arc_stroke(arc: &Arc3, radius: f64) -> Ring {
    let Some(sweep) = arc.sweep().filter(|_| !nearly_straight(arc)) else {
        return line_stroke(arc.start, arc.end, radius, 0);
    };
    let Sweep {
        cx, cy, radius: middle, ..
    } = sweep;
    // Anticlockwise in these coordinates, whichever way it was drawn.
    let (from, by) = if sweep.by < 0.0 {
        (sweep.from + sweep.by, -sweep.by)
    } else {
        (sweep.from, sweep.by)
    };
    let end = |angle: f64| (cx + middle * angle.cos(), cy + middle * angle.sin());
    let mut ring = Ring::new();
    add_arc(&mut ring, end(from), radius, from - PI, PI, Stray::Out);
    add_arc(&mut ring, (cx, cy), middle + radius, from, by, Stray::Out);
    add_arc(&mut ring, end(from + by), radius, from + by, PI, Stray::Out);
    if middle > radius {
        add_arc(&mut ring, (cx, cy), middle - radius, from + by, -by, Stray::In);
    }
    ring
}

fn nearly_straight(arc: &Arc3) -> bool {
    let (chord, mid) = (arc.end - arc.start, arc.mid - arc.start);
    let length = (chord.x as f64).hypot(chord.y as f64);
    let cross = chord.x as f64 * mid.y as f64 - chord.y as f64 * mid.x as f64;
    length > 0.0 && cross.abs() <= length
}
