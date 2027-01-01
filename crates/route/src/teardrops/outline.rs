//! Outlines of pads and vias as convex rings, as KiCad turns them into polygons for teardrops, and what is asked of
//! such rings.

use std::f64::consts::TAU;

use ecad_model::{Pad, PadShape, Placement, Point};
use ecad_rules::shape::{Core, pad};

use crate::shape::convex;

/// How far a polygon may be inside the true round outline, as KiCad's `m_MaxError` by default.
const MAX_ERROR: f64 = 5_000.0;

/// A circle with its corners on it, as `TransformCircleToPolygon` makes it with `ERROR_INSIDE`, of at least 16 sides.
pub(crate) fn circle(centre: Point, radius: f64) -> Vec<Point> {
    let sides = circle_sides(radius).max(16);
    (0..sides)
        .map(|n| {
            let angle = n as f64 * TAU / sides as f64;
            at(centre, radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// The copper of a pad that is not a shape of its own, which is always convex. `None` for one that is.
pub(crate) fn pad_ring(p: &Pad, place: &Placement) -> Option<Vec<Point>> {
    if matches!(p.shape, PadShape::Custom { .. }) {
        return None;
    }
    let mut points = Vec::new();
    for part in pad(p, place, 0) {
        let corners: Vec<Point> = match &part.core {
            Core::Point(c) => vec![*c],
            Core::Line(a, b) => vec![*a, *b],
            Core::Area(area) => area.rings().concat(),
            Core::Arc(..) => return None,
        };
        for c in corners {
            if part.radius > 0.0 {
                points.extend(circle(c, part.radius));
            } else {
                points.push(c);
            }
        }
    }
    let ring = convex(&mut points);
    (ring.len() >= 3).then_some(ring)
}

/// Whether a point is inside a convex ring, or on its edge.
pub(crate) fn contains(ring: &[Point], p: Point) -> bool {
    let (mut left, mut right) = (false, false);
    for (a, b) in sides(ring) {
        let turn = cross(b - a, p - a);
        left |= turn > 0.0;
        right |= turn < 0.0;
    }
    !(left && right)
}

/// Whether a point is inside a ring of any shape, by how often a line to its right crosses the sides.
pub(crate) fn encloses(ring: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in sides(ring) {
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x as f64 + (p.y - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64;
            inside ^= (p.x as f64) < x;
        }
    }
    inside
}

/// What of a convex ring is inside another convex ring, by Sutherland and Hodgman's way.
pub(crate) fn clip(ring: &[Point], by: &[Point]) -> Vec<Point> {
    let turn = twice_area(by).signum();
    let mut out = ring.to_vec();
    for (a, b) in sides(by) {
        let inside = |p: Point| cross(b - a, p - a) * turn >= 0.0;
        let before = std::mem::take(&mut out);
        for (p, q) in sides(&before) {
            match (inside(p), inside(q)) {
                (true, true) => out.push(q),
                (true, false) => out.extend(crossing(p, q, a, b)),
                (false, true) => out.extend(crossing(p, q, a, b).into_iter().chain([q])),
                (false, false) => {}
            }
        }
    }
    out
}

/// Where the line from `a` to `b` crosses the sides of a ring, as far along it as each is, in the order of the ring.
pub(crate) fn crossings(ring: &[Point], a: Point, b: Point) -> Vec<(Point, f64)> {
    let length = a.distance(b);
    sides(ring)
        .filter_map(|(p, q)| {
            let at = crossing(a, b, p, q)?;
            let on_side = (at.distance(p) + at.distance(q) - p.distance(q)).abs() <= 2.0;
            let on_line = (at.distance(a) + at.distance(b) - length).abs() <= 2.0;
            (on_side && on_line).then(|| (at, at.distance(a)))
        })
        .collect()
}

/// The area inside a ring, whichever way round it goes.
pub(crate) fn area(ring: &[Point]) -> f64 {
    twice_area(ring).abs() / 2.0
}

/// A point moved by an amount, rounded to the nanometre as KiCad rounds.
pub(crate) fn at(p: Point, x: f64, y: f64) -> Point {
    Point::new(p.x + x.round() as i64, p.y + y.round() as i64)
}

pub(crate) fn cross(u: Point, v: Point) -> f64 {
    u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64
}

/// Whether a point is at least so far from the rim of an area and of the holes in it. An area is one ring, in which lines
/// without width lead to each hole and back. There is copper on both sides of those.
pub(crate) fn is_off_rim(ring: &[Point], p: Point, least: f64) -> bool {
    let mut near = sides(ring).filter(|&(a, b)| from_leg(a, b, p) < least);
    near.all(|(a, b)| sides(ring).any(|side| side == (b, a)))
}

/// How far a point is from the straight piece between two points.
pub(crate) fn from_leg(a: Point, b: Point, p: Point) -> f64 {
    let (ab, ap) = (b - a, p - a);
    let length = ab.x as f64 * ab.x as f64 + ab.y as f64 * ab.y as f64;
    let t = if length == 0.0 {
        0.0
    } else {
        ((ap.x as f64 * ab.x as f64 + ap.y as f64 * ab.y as f64) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (
        a.x as f64 + ab.x as f64 * t - p.x as f64,
        a.y as f64 + ab.y as f64 * t - p.y as f64,
    );
    x.hypot(y)
}

/// How many sides KiCad gives a circle, from `GetArcToSegmentCount` in `libs/kimath/src/geometry/geometry_utils.cpp`.
fn circle_sides(radius: f64) -> usize {
    let error = MAX_ERROR / radius.max(1.0);
    let step = (2.0 * (1.0 - error.min(1.0)).acos().to_degrees()).min(360.0 / 8.0);
    ((360.0 / step).round() as usize).max(2)
}

fn sides(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

fn twice_area(ring: &[Point]) -> f64 {
    sides(ring).map(|(a, b)| cross(a, b)).sum()
}

/// Where the lines through two pairs of points cross, if they are not parallel.
fn crossing(a: Point, b: Point, p: Point, q: Point) -> Option<Point> {
    let (d, e) = (b - a, q - p);
    let det = cross(d, e);
    if det == 0.0 {
        return None;
    }
    let t = cross(p - a, e) / det;
    Some(at(a, d.x as f64 * t, d.y as f64 * t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_of_a_via_has_its_corners_on_it() {
        let ring = circle(Point::ZERO, 300_000.0);
        assert!(ring.len() >= 16);
        assert!(ring.iter().all(|p| (p.distance(Point::ZERO) - 300_000.0).abs() <= 1.0));
    }

    #[test]
    fn clipping_a_square_by_a_strip_keeps_the_middle() {
        let square = vec![
            Point::new(-10, -10),
            Point::new(10, -10),
            Point::new(10, 10),
            Point::new(-10, 10),
        ];
        let strip = vec![
            Point::new(-20, -4),
            Point::new(20, -4),
            Point::new(20, 4),
            Point::new(-20, 4),
        ];
        let kept = clip(&square, &strip);
        assert_eq!(area(&kept), 20.0 * 8.0);
        assert!(contains(&kept, Point::new(9, 3)) && !contains(&kept, Point::new(0, 5)));
    }

    #[test]
    fn a_line_out_of_a_square_crosses_it_once() {
        let square = vec![
            Point::new(-10, -10),
            Point::new(10, -10),
            Point::new(10, 10),
            Point::new(-10, 10),
        ];
        let found = crossings(&square, Point::ZERO, Point::new(30, 0));
        assert_eq!(found, vec![(Point::new(10, 0), 10.0)]);
        assert!(encloses(&square, Point::new(5, 5)) && !encloses(&square, Point::new(15, 5)));
    }
}
