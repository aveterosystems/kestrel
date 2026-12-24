//! The edge of a solid as closed rings.

use std::f64::consts::{PI, TAU};

use ecad_model::*;

use super::{Solid, at};

impl Solid {
    /// The edge of the solid as closed rings, never further than `tolerance` from the real one.
    pub(crate) fn outline(&self, tolerance: Nm) -> Polygon {
        let mut ring = vec![];
        let mut fan = |c: Point, r: f64, from: f64, by: f64| fan(c, r, from, by, tolerance, &mut ring);
        match self {
            Self::Line { a, b, r } => {
                let d = *b - *a;
                let along = (d.y as f64).atan2(d.x as f64);
                fan(*a, *r, along + PI / 2.0, PI);
                fan(*b, *r, along - PI / 2.0, PI);
            }
            Self::Arc {
                c,
                radius,
                mid,
                half,
                r,
                ..
            } => {
                if *half >= PI - 1e-9 {
                    return round(*c, *radius, *r, tolerance);
                }
                let end = |s: f64| at(*c, radius * (mid + s * half).cos(), radius * (mid + s * half).sin());
                fan(*c, radius + r, mid - half, half * 2.0);
                fan(end(1.0), *r, mid + half, PI);
                fan(*c, (radius - r).max(0.0), mid + half, -half * 2.0);
                fan(end(-1.0), *r, mid - half + PI, PI);
            }
            Self::Box { c, half, r, angle } => {
                let r = r.min(half.0).min(half.1);
                let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
                for (i, (x, y)) in corners.into_iter().enumerate() {
                    let corner = at(Point::ZERO, x * (half.0 - r), y * (half.1 - r));
                    fan(corner, r, i as f64 * PI / 2.0, PI / 2.0);
                }
                ring.iter_mut().for_each(|p| *p = p.rotated(*angle) + *c);
            }
            Self::Poly(rings) => return rings.clone(),
        }
        vec![ring]
    }
}

/// An arc that closes on itself: a ring, or a disc once its line covers the middle.
fn round(c: Point, radius: f64, r: f64, tolerance: Nm) -> Polygon {
    let circle = |r: f64| {
        let mut ring = vec![];
        fan(c, r, 0.0, TAU, tolerance, &mut ring);
        ring
    };
    if radius > r {
        vec![circle(radius + r), circle(radius - r)]
    } else {
        vec![circle(radius + r)]
    }
}

/// Adds points round `c`, close enough together that the lines between them stay within `tolerance`.
fn fan(c: Point, r: f64, from: f64, by: f64, tolerance: Nm, out: &mut Vec<Point>) {
    if r < 1.0 {
        return out.push(c);
    }
    let step = 2.0 * (1.0 - (tolerance as f64 / r).min(1.0)).acos();
    let n = (by.abs() / step).ceil().max(1.0) as usize;
    out.extend((0..=n).map(|i| {
        let a = from + by * i as f64 / n as f64;
        at(c, r * a.cos(), r * a.sin())
    }));
}
