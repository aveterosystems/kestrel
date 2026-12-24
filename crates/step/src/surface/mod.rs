//! Surfaces that faces lie on, each with two coordinates of its own.
//!
//! `reading` takes them from the file, `finding` gives the coordinates of a point, and `steps` says
//! how fine to cut.

mod finding;
mod reading;
mod steps;

use std::f64::consts::TAU;

use glam::{DVec2, DVec3, DVec4};

use crate::curve::Curve;
use crate::frame::Frame;
use crate::spline::{Knots, divide};

pub use finding::Place;

/// A surface without its edges.
#[derive(Clone, Debug)]
pub enum Surface {
    /// Its own x and y.
    Plane(Frame),
    /// Radius at the origin, and how much it grows for each step along the axis. No growth is a cylinder.
    Cone(Frame, f64, f64),
    Sphere(Frame, f64),
    /// The radius of the ring, and that of the tube.
    Torus(Frame, f64, f64),
    /// Knots each way and control points, all those along the second way together.
    Spline(Knots, Knots, Vec<DVec4>),
    /// A curve pulled along a direction.
    Extrusion(Curve, DVec3),
    /// A curve turned about the axis of the frame.
    Revolution(Curve, Frame),
}

/// A point, and how it moves with each coordinate.
type Moving = (DVec3, DVec3, DVec3);

impl Surface {
    /// The point at two coordinates.
    pub fn at(&self, u: f64, v: f64) -> DVec3 {
        self.moving(u, v).0
    }

    fn moving(&self, u: f64, v: f64) -> Moving {
        let (s, c) = u.sin_cos();
        match self {
            Self::Plane(f) => (f.out(u, v, 0.0), f.x, f.y),
            Self::Cone(f, r, grow) => {
                let r = r + v * grow;
                (
                    f.out(r * c, r * s, v),
                    f.y * (r * c) - f.x * (r * s),
                    f.z + (f.x * c + f.y * s) * *grow,
                )
            }
            Self::Sphere(f, r) => {
                let (sv, cv) = v.sin_cos();
                let out = f.x * c + f.y * s;
                (
                    f.at + (out * cv + f.z * sv) * *r,
                    (f.y * c - f.x * s) * (cv * r),
                    (f.z * cv - out * sv) * *r,
                )
            }
            Self::Torus(f, big, r) => {
                let (sv, cv) = v.sin_cos();
                let out = f.x * c + f.y * s;
                let ring = big + r * cv;
                (
                    f.at + out * ring + f.z * (r * sv),
                    (f.y * c - f.x * s) * ring,
                    (f.z * cv - out * sv) * *r,
                )
            }
            Self::Spline(ku, kv, points) => spline(ku, kv, points, u, v),
            Self::Extrusion(curve, dir) => {
                let (at, along) = curve.both(u);
                (at + *dir * v, along, *dir)
            }
            Self::Revolution(curve, f) => {
                let (at, along) = curve.both(v);
                let turn = |p: DVec3| f.x * (p.x * c - p.y * s) + f.y * (p.x * s + p.y * c) + f.z * p.z;
                let p = f.local(at);
                let to = turn(p);
                (
                    f.at + to,
                    f.z.cross(to),
                    turn(DVec3::new(along.dot(f.x), along.dot(f.y), along.dot(f.z))),
                )
            }
        }
    }

    /// Straight up from the surface, on the side the file calls its outside.
    pub fn normal(&self, u: f64, v: f64) -> DVec3 {
        let (_, a, b) = self.moving(u, v);
        if let Some(n) = a
            .cross(b)
            .try_normalize()
            .filter(|_| a.cross(b).length() > 1e-9 * (a.length() * b.length()))
        {
            return n;
        }
        // At a pole one of them stands still, so look a little to the side.
        let (lo, hi) = self.range();
        let middle = (lo + hi) / 2.0;
        let nudge = |x: f64, m: f64, wide: f64| x + (m - x).signum() * wide * 1e-3;
        let wide = |a: f64, b: f64| if (b - a).is_finite() { b - a } else { 1.0 };
        let (_, a, b) = self.moving(
            nudge(
                u,
                if middle.x.is_finite() { middle.x } else { u + 1.0 },
                wide(lo.x, hi.x),
            ),
            nudge(v, if middle.y.is_finite() { middle.y } else { 0.0 }, wide(lo.y, hi.y)),
        );
        a.cross(b).normalize_or(DVec3::Z)
    }

    /// Where the coordinates begin and end.
    fn range(&self) -> (DVec2, DVec2) {
        let endless = (f64::NEG_INFINITY, f64::INFINITY);
        let (u, v) = match self {
            Self::Plane(_) => (endless, endless),
            Self::Cone(..) => ((0.0, TAU), endless),
            Self::Sphere(..) => ((0.0, TAU), (-TAU / 4.0, TAU / 4.0)),
            Self::Torus(..) => ((0.0, TAU), (0.0, TAU)),
            Self::Spline(ku, kv, _) => (ku.range(), kv.range()),
            Self::Extrusion(c, _) => (c.range().unwrap_or(endless), endless),
            Self::Revolution(c, _) => ((0.0, TAU), c.range().unwrap_or(endless)),
        };
        (DVec2::new(u.0, v.0), DVec2::new(u.1, v.1))
    }

    /// After how much each coordinate is back at the same place. Zero is never.
    pub fn period(&self) -> [f64; 2] {
        let curve = |c: &Curve| c.range().filter(|_| c.closed()).map_or(0.0, |(a, b)| b - a);
        match self {
            Self::Plane(_) => [0.0, 0.0],
            Self::Cone(..) | Self::Sphere(..) => [TAU, 0.0],
            Self::Torus(..) => [TAU, TAU],
            Self::Extrusion(c, _) => [curve(c), 0.0],
            Self::Revolution(c, _) => [TAU, curve(c)],
            Self::Spline(ku, kv, _) => self.spline_period(ku.range(), kv.range()),
        }
    }

    /// A spline comes back where both ends are the same all along.
    fn spline_period(&self, (a, b): (f64, f64), (c, d): (f64, f64)) -> [f64; 2] {
        let same = |f: &dyn Fn(f64) -> (DVec3, DVec3)| {
            (0..=8).all(|i| {
                let (p, q) = f(i as f64 / 8.0);
                p.distance(q) < 1e-5
            })
        };
        let u = same(&|t| (self.at(a, c + (d - c) * t), self.at(b, c + (d - c) * t)));
        let v = same(&|t| (self.at(a + (b - a) * t, c), self.at(a + (b - a) * t, d)));
        [if u { b - a } else { 0.0 }, if v { d - c } else { 0.0 }]
    }
}

fn spline(ku: &Knots, kv: &Knots, points: &[DVec4], u: f64, v: f64) -> Moving {
    let ((i, [nu, du]), (j, [nv, dv])) = (ku.weigh(u), kv.weigh(v));
    let mut sums = [DVec4::ZERO; 3];
    for a in 0..=ku.degree {
        let row = &points[(i + a) * kv.count + j..][..=kv.degree];
        let (mut at, mut slope) = (DVec4::ZERO, DVec4::ZERO);
        for (b, p) in row.iter().enumerate() {
            at += *p * nv[b];
            slope += *p * dv[b];
        }
        sums[0] += at * nu[a];
        sums[1] += at * du[a];
        sums[2] += slope * nu[a];
    }
    let (at, along) = divide(sums[0], sums[1]);
    (at, along, divide(sums[0], sums[2]).1)
}
