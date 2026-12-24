//! Surfaces that faces lie on, each with two coordinates of its own.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3, DVec4};

use crate::{
    curve::{Curve, Frame, Knots, Spacing, angle, divide, step, weighted},
    parse::{File, Value},
};

#[derive(Clone, Debug)]
pub enum Surface {
    Plane(Frame),
    /// Radius at the origin, and how much it grows for each step along the axis. No growth is a cylinder.
    Cone(Frame, f64, f64),
    Sphere(Frame, f64),
    Torus(Frame, f64, f64),
    /// Knots each way and control points, all those along the second way together.
    Spline(Knots, Knots, Vec<DVec4>),
    /// A curve pulled along a direction.
    Extrusion(Curve, DVec3),
    /// A curve turned about the axis of the frame.
    Revolution(Curve, Frame),
}

/// A place on a surface. The first coordinate is missing where every value of it is the same place, as at a pole.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub u: Option<f64>,
    pub v: f64,
}

impl Place {
    fn new(u: Option<f64>, v: f64) -> Self {
        Self { u, v }
    }
}

impl File<'_> {
    pub fn surface(&self, id: u32) -> Option<Surface> {
        self.surface_in(id, 0)
    }

    fn surface_in(&self, id: u32, depth: usize) -> Option<Surface> {
        let v = self.any(id);
        let n = |i: usize| v.get(i).and_then(Value::number);
        let to = |i: usize| v.get(i).and_then(Value::id);
        Some(match self.name(id) {
            "PLANE" => Surface::Plane(self.frame(to(1)?)?),
            "CYLINDRICAL_SURFACE" => Surface::Cone(self.frame(to(1)?)?, n(2)?, 0.0),
            "CONICAL_SURFACE" => Surface::Cone(self.frame(to(1)?)?, n(2)?, (n(3)? * self.angle).tan()),
            "SPHERICAL_SURFACE" => Surface::Sphere(self.frame(to(1)?)?, n(2)?),
            "TOROIDAL_SURFACE" | "DEGENERATE_TOROIDAL_SURFACE" => Surface::Torus(self.frame(to(1)?)?, n(2)?, n(3)?),
            "SURFACE_OF_LINEAR_EXTRUSION" => {
                let along = self.get(to(2)?, "VECTOR")?;
                Surface::Extrusion(
                    self.curve(to(1)?)?,
                    self.direction(along.get(1)?.id()?)?.try_normalize()?,
                )
            }
            "SURFACE_OF_REVOLUTION" => Surface::Revolution(self.curve(to(1)?)?, self.frame(to(2)?)?),
            "RECTANGULAR_TRIMMED_SURFACE" | "CURVE_BOUNDED_SURFACE" if depth < 8 => {
                self.surface_in(to(1)?, depth + 1)?
            }
            _ => {
                let (shape, spacing) = if let Some(plain) = self.plain_spline(id, "SURFACE") {
                    plain
                } else {
                    let whole = self.get(id, "B_SPLINE_SURFACE_WITH_KNOTS")?;
                    if whole.len() > 11 {
                        (whole[1..4].to_vec(), Spacing::Given(whole[8..12].to_vec()))
                    } else {
                        (self.get(id, "B_SPLINE_SURFACE")?, Spacing::Given(whole))
                    }
                };
                let rows = shape.get(2)?.list();
                let points: Option<Vec<_>> = rows.iter().flat_map(Value::ids).map(|p| self.point(p)).collect();
                let points = points?;
                let across = points.len() / rows.len().max(1);
                let u = spacing.knots(shape.first()?.number(), rows.len(), 0, 2)?;
                let v = spacing.knots(shape.get(1)?.number(), across, 1, 3)?;
                if points.len() != u.count * v.count {
                    return None;
                }
                let weights = self.get(id, "RATIONAL_B_SPLINE_SURFACE");
                Surface::Spline(u, v, weighted(&points, weights.as_ref().and_then(|w| w.first()))?)
            }
        })
    }
}

impl Surface {
    pub fn at(&self, u: f64, v: f64) -> DVec3 {
        self.all(u, v).0
    }

    /// The point, and how it moves with each coordinate.
    fn all(&self, u: f64, v: f64) -> (DVec3, DVec3, DVec3) {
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
            Self::Spline(ku, kv, points) => {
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
        let (_, a, b) = self.all(u, v);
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
        let (_, a, b) = self.all(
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
            Self::Spline(ku, kv, _) => {
                let ((a, b), (c, d)) = (ku.range(), kv.range());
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
    }

    /// Where on the surface a point is, starting from a place close to it if there is one.
    pub fn find(&self, p: DVec3, near: Option<Place>) -> Place {
        match self {
            Self::Plane(f) => {
                let l = f.local(p);
                Place::new(Some(l.x), l.y)
            }
            Self::Cone(f, ..) => {
                let l = f.local(p);
                Place::new(angle(l.truncate()), l.z)
            }
            Self::Sphere(f, r) => {
                let l = f.local(p);
                let flat = l.truncate().length();
                Place::new(angle(l.truncate()).filter(|_| flat > r * 1e-6), l.z.atan2(flat))
            }
            Self::Torus(f, big, _) => {
                let l = f.local(p);
                Place::new(angle(l.truncate()), l.z.atan2(l.truncate().length() - big))
            }
            Self::Extrusion(c, dir) => {
                let flat = |q: DVec3| q - *dir * q.dot(*dir);
                let start = if let Curve::Line(at, along) = c {
                    (p - *at).dot(*along)
                } else {
                    0.0
                };
                let u = c.nearest(near.and_then(|n| n.u), start, |q| flat(q).distance(flat(p)));
                Place::new(Some(u), (p - c.at(u)).dot(*dir))
            }
            Self::Revolution(c, f) => {
                let around = |q: DVec3| {
                    let l = f.local(q);
                    DVec2::new(l.truncate().length(), l.z)
                };
                let start = if let Curve::Line(at, along) = c {
                    (p - *at).dot(*along)
                } else {
                    0.0
                };
                let v = c.nearest(near.map(|n| n.v), start, |q| around(q).distance(around(p)));
                let turned = angle(f.local(p).truncate()).zip(angle(f.local(c.at(v)).truncate()));
                Place::new(turned.map(|(a, b)| a - b), v)
            }
            Self::Spline(ku, kv, _) => {
                let (lo, hi) = self.range();
                let period = self.period();
                let start = near.and_then(|n| {
                    let wrap = |x: f64, lo: f64, p: f64| if p > 0.0 { lo + (x - lo).rem_euclid(p) } else { x };
                    Some(DVec2::new(wrap(n.u?, lo.x, period[0]), wrap(n.v, lo.y, period[1])))
                });
                if let Some((at, miss)) = start.map(|s| self.walk(p, s))
                    && miss < 1e-5
                {
                    return Place::new(Some(at.x), at.y);
                }
                let mut n = [(ku.count * 2).max(6), (kv.count * 2).max(6)];
                while n[0] * n[1] > 4000 {
                    n = n.map(|n| (n * 3 / 4).max(6));
                }
                let grid = (0..=n[0]).flat_map(|i| (0..=n[1]).map(move |j| (i, j)));
                let mut all: Vec<(f64, DVec2)> = grid
                    .map(|(i, j)| {
                        let at = lo + (hi - lo) * DVec2::new(i as f64 / n[0] as f64, j as f64 / n[1] as f64);
                        (self.at(at.x, at.y).distance_squared(p), at)
                    })
                    .collect();
                all.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut best = (all[0].1, f64::MAX);
                for (_, at) in all.into_iter().take(6) {
                    let found = self.walk(p, at);
                    if found.1 < best.1 {
                        best = found;
                    }
                    if best.1 < 1e-5 {
                        break;
                    }
                }
                Place::new(Some(best.0.x), best.0.y)
            }
        }
    }

    /// Steps towards the place nearest to `p`, and says how far off it ends up. Gauss and Newton's way.
    fn walk(&self, p: DVec3, mut at: DVec2) -> (DVec2, f64) {
        let (lo, hi) = self.range();
        let mut miss = f64::MAX;
        for _ in 0..24 {
            let (q, a, b) = self.all(at.x, at.y);
            let off = p - q;
            miss = off.length();
            if miss < 1e-9 {
                break;
            }
            let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
            let (x, y) = (off.dot(a), off.dot(b));
            // A little damping keeps it from leaping away where the surface comes to a point.
            let (aa, bb) = (aa * (1.0 + 1e-9) + 1e-18, bb * (1.0 + 1e-9) + 1e-18);
            let det = aa * bb - ab * ab;
            let by = if det.abs() > 1e-14 * aa * bb {
                DVec2::new(x * bb - y * ab, y * aa - x * ab) / det
            } else {
                DVec2::new(x / aa, 0.0)
            };
            let to = (at + by).clamp(lo, hi);
            if to.distance(at) < 1e-13 * (hi - lo).length() {
                break;
            }
            at = to;
        }
        (at, miss)
    }

    /// How far each coordinate may go before a flat piece strays more than `tolerance`, over a part of the surface.
    pub fn steps(&self, lo: DVec2, hi: DVec2, tolerance: f64) -> DVec2 {
        // Straight ways need no more than a couple of steps.
        let straight = |a: f64, b: f64| ((b - a) / 2.0).max(1e-9);
        match self {
            Self::Plane(_) => DVec2::ONE,
            Self::Cone(_, r, grow) => {
                let r = (r + lo.y * grow).abs().max((r + hi.y * grow).abs());
                DVec2::new(step(r, tolerance), straight(lo.y, hi.y))
            }
            Self::Sphere(_, r) => DVec2::splat(step(*r, tolerance)),
            Self::Torus(_, big, r) => DVec2::new(step(big + r, tolerance), step(*r, tolerance)),
            Self::Extrusion(c, _) => DVec2::new(bend(|t| c.at(t), lo.x, hi.x, tolerance), straight(lo.y, hi.y)),
            Self::Revolution(c, f) => {
                let far = (0..=8)
                    .map(|i| f.local(c.at(lo.y + (hi.y - lo.y) * i as f64 / 8.0)).truncate().length())
                    .fold(0.0, f64::max);
                DVec2::new(step(far, tolerance), bend(|t| c.at(t), lo.y, hi.y, tolerance))
            }
            Self::Spline(..) => {
                let line = |k: usize| k as f64 / 4.0;
                let least = |all: [f64; 5]| all.into_iter().fold(f64::MAX, f64::min);
                DVec2::new(
                    least(
                        [0, 1, 2, 3, 4]
                            .map(|k| bend(|t| self.at(t, lo.y + (hi.y - lo.y) * line(k)), lo.x, hi.x, tolerance)),
                    ),
                    least(
                        [0, 1, 2, 3, 4]
                            .map(|k| bend(|t| self.at(lo.x + (hi.x - lo.x) * line(k), t), lo.y, hi.y, tolerance)),
                    ),
                )
            }
        }
    }
}

/// The step along a curve that keeps chords within `tolerance`, from how much it bends at its worst.
fn bend(f: impl Fn(f64) -> DVec3, a: f64, b: f64, tolerance: f64) -> f64 {
    const N: usize = 64;
    let p: Vec<DVec3> = (0..=N).map(|i| f(a + (b - a) * i as f64 / N as f64)).collect();
    let worst = p
        .windows(3)
        .map(|w| (w[0] - w[1] * 2.0 + w[2]).length() / 8.0)
        .fold(0.0, f64::max);
    let n = (N as f64 * (worst / tolerance).sqrt()).clamp(1.0, 400.0);
    ((b - a) / n / if n < 2.0 { 2.0 } else { 1.0 }).max(1e-9)
}
