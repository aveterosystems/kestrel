//! Turns corners into arcs.

use std::ops::RangeInclusive;

use ecad_model::{Arc3, Nm, Point, TrackShape};

use crate::room::Room;
use crate::shape::{Path, unit};

/// An arc uses up to this much of the legs on both sides of it.
pub(crate) const LONGEST: f64 = 1_500_000.0;

/// How often a smaller arc is tried where one does not fit.
pub(crate) const TRIES: usize = 5;

/// How far a track turns at a corner that is rounded, in degrees.
pub(crate) const SHARP: RangeInclusive<f64> = 1.0..=136.0;

/// The lines and arcs of a path. Corners without room for an arc stay sharp.
pub(crate) fn rounded(room: &mut Room, path: &Path) -> Vec<TrackShape> {
    let points = path.points();
    let mut shapes = Vec::with_capacity(points.len() * 2);
    let Some(mut from) = path.start() else {
        return shapes;
    };
    for corner in points.windows(3) {
        if let Some(arc) = arc(room, corner[0], corner[1], corner[2]) {
            shapes.push(TrackShape::Line {
                start: from,
                end: arc.start,
            });
            shapes.push(TrackShape::Arc(arc));
            from = arc.end;
        } else {
            shapes.push(TrackShape::Line {
                start: from,
                end: corner[1],
            });
            from = corner[1];
        }
    }
    if let Some(end) = path.end().filter(|&end| end != from) {
        shapes.push(TrackShape::Line { start: from, end });
    }
    shapes.retain(|s| !matches!(s, TrackShape::Line { start, end } if start == end));
    shapes
}

fn arc(room: &mut Room, before: Point, at: Point, after: Point) -> Option<Arc3> {
    if !SHARP.contains(&turn_at(at, before, after).to_degrees()) {
        return None;
    }
    let mut length = (at.distance(before).min(at.distance(after)) / 2.0).min(LONGEST);
    for _ in 0..TRIES {
        let arc = tangent(at, before, after, length);
        if room.is_arc_clear(&arc) {
            return Some(arc);
        }
        length /= 2.0;
    }
    None
}

/// The arc that leaves both legs `length` from their corner. The legs go to `before` and `after`.
pub(crate) fn tangent(at: Point, before: Point, after: Point, length: f64) -> Arc3 {
    let along = |to: Point| {
        let (x, y) = unit(at, to);
        // Whole steps in each axis keep the legs exactly level or slanted.
        let steps = (length / x.hypot(y).max(f64::EPSILON)).round();
        at + Point::new((x * steps).round() as Nm, (y * steps).round() as Nm)
    };
    let (start, end) = (along(before), along(after));
    // From the corner towards the middle of the circle lies the nearest place of the arc.
    let half = turn_at(at, before, after) / 2.0;
    let radius = length / half.tan();
    let to_arc = radius / half.cos() - radius;
    let middle = Point::new((start.x + end.x) / 2, (start.y + end.y) / 2);
    let share = to_arc / at.distance(middle).max(1.0);
    let go = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
    Arc3 {
        start,
        mid: Point::new(go(at.x, middle.x), go(at.y, middle.y)),
        end,
    }
}

/// How far a track turns at a corner, in radians.
pub(crate) fn turn_at(at: Point, before: Point, after: Point) -> f64 {
    let (back, on) = (before - at, after - at);
    let (bx, by, ox, oy) = (back.x as f64, back.y as f64, on.x as f64, on.y as f64);
    std::f64::consts::PI - (bx * oy - by * ox).atan2(bx * ox + by * oy).abs()
}
