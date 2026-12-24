//! How far places are from solids, how large those are, and what they touch.

use std::f64::consts::{PI, TAU};

use ecad_model::*;

use super::{Solid, TOLERANCE, at};

impl Solid {
    /// The smallest upright box around it.
    pub(crate) fn bounds(&self) -> Rect {
        match self {
            Self::Line { a, b, r } => Rect::around([*a, *b]).grown(r.ceil() as Nm),
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let mut out =
                    Rect::around([-half, *half].map(|h| at(*c, radius * (mid + h).cos(), radius * (mid + h).sin())));
                for quarter in 0..4 {
                    let a = quarter as f64 * PI / 2.0;
                    let off = (a - mid + PI).rem_euclid(TAU) - PI;
                    if off.abs() <= *half {
                        out.add(at(*c, radius * a.cos(), radius * a.sin()));
                    }
                }
                out.grown(r.ceil() as Nm)
            }
            Self::Box { .. } => Rect::around(self.outline(TOLERANCE).concat()).grown(1),
            Self::Poly(rings) => Rect::around(rings.iter().flatten().copied()),
        }
    }

    /// How far a place is from its edge, below zero inside.
    pub(crate) fn distance(&self, p: Point) -> f64 {
        match self {
            Self::Line { a, b, r } => line_distance(p, *a, *b) - r,
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                let q = p - *c;
                let (x, y) = (q.x as f64, q.y as f64);
                let off = (y.atan2(x) - mid + PI).rem_euclid(TAU) - PI;
                if off.abs() <= *half {
                    (x.hypot(y) - radius).abs() - r
                } else {
                    let end = mid + half.copysign(off);
                    (x - radius * end.cos()).hypot(y - radius * end.sin()) - r
                }
            }
            Self::Box { c, half, r, angle } => {
                let q = (p - *c).rotated(-angle);
                let (x, y) = ((q.x as f64).abs() - half.0 + r, (q.y as f64).abs() - half.1 + r);
                x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - r
            }
            Self::Poly(rings) => {
                let d = rings
                    .iter()
                    .flat_map(|r| edges(r))
                    .map(|(a, b)| line_distance(p, a, b))
                    .fold(f64::MAX, f64::min);
                if inside(p, rings) { -d } else { d }
            }
        }
    }

    /// Whether any of it lies in `area`.
    pub(crate) fn touches(&self, area: &Rect) -> bool {
        if !self.bounds().intersects(area) {
            return false;
        }
        let corners = corners(area);
        let outline = self.outline(10 * TOLERANCE);
        outline.iter().flatten().any(|&p| area.contains(p))
            || self.distance(corners[0]) <= 0.0
            || outline
                .iter()
                .flat_map(|r| edges(r))
                .any(|(a, b)| edges(&corners).any(|(c, d)| cross(a, b, c, d)))
    }
}

/// How far a place is from a line without width.
pub(crate) fn line_distance(p: Point, a: Point, b: Point) -> f64 {
    let along = along(p, a, b);
    let d = b - a;
    let q = p - a;
    (q.x as f64 - along * d.x as f64).hypot(q.y as f64 - along * d.y as f64)
}

/// How far along a line the nearest place to `p` is, from 0 to 1.
pub(crate) fn along(p: Point, a: Point, b: Point) -> f64 {
    let (d, q) = (b - a, p - a);
    let (dx, dy) = (d.x as f64, d.y as f64);
    let len = dx * dx + dy * dy;
    if len == 0.0 {
        0.0
    } else {
        ((q.x as f64 * dx + q.y as f64 * dy) / len).clamp(0.0, 1.0)
    }
}

/// Whether a place is in an outline with holes.
pub(crate) fn inside(p: Point, rings: &[Vec<Point>]) -> bool {
    let mut odd = false;
    for ring in rings {
        let Some(&last) = ring.last() else { continue };
        let mut b = last;
        for &a in ring {
            if (a.y > p.y) != (b.y > p.y) {
                let x = (b.x - a.x) as f64 * (p.y - a.y) as f64 / (b.y - a.y) as f64 + a.x as f64;
                odd ^= (p.x as f64) < x;
            }
            b = a;
        }
    }
    odd
}

/// Consecutive pairs of a ring, the closing one included.
pub(crate) fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

/// The corners of a box, one after the other round it.
pub(crate) fn corners(r: &Rect) -> [Point; 4] {
    [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)]
}

/// Whether the line from `a` to `b` crosses the one from `c` to `d`.
fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| {
        let (u, v) = (p - o, q - o);
        (u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64).signum()
    };
    side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
}
