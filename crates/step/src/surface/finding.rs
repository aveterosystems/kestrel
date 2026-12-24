//! The coordinates of a point on a surface.

use glam::{DVec2, DVec3};

use super::Surface;
use crate::curve::Curve;
use crate::frame::{Frame, angle};

/// A place this near to a point is where the point is.
const CLOSE: f64 = 1e-5;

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

impl Surface {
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
            Self::Extrusion(curve, along) => on_extrusion(curve, *along, p, near),
            Self::Revolution(curve, axis) => on_revolution(curve, axis, p, near),
            Self::Spline(ku, kv, _) => self.on_spline([ku.count, kv.count], p, near),
        }
    }

    fn on_spline(&self, counts: [usize; 2], p: DVec3, near: Option<Place>) -> Place {
        let start = near.and_then(|n| {
            let (lo, _) = self.range();
            let period = self.period();
            let wrap = |x: f64, lo: f64, p: f64| if p > 0.0 { lo + (x - lo).rem_euclid(p) } else { x };
            Some(DVec2::new(wrap(n.u?, lo.x, period[0]), wrap(n.v, lo.y, period[1])))
        });
        if let Some((at, miss)) = start.map(|s| self.walk(p, s))
            && miss < CLOSE
        {
            return Place::new(Some(at.x), at.y);
        }
        let likely = self.likely(counts, p);
        let mut best = (likely[0], f64::MAX);
        for at in likely {
            let found = self.walk(p, at);
            if found.1 < best.1 {
                best = found;
            }
            if best.1 < CLOSE {
                break;
            }
        }
        Place::new(Some(best.0.x), best.0.y)
    }

    /// The best places of a grid over the whole surface to start looking from.
    fn likely(&self, counts: [usize; 2], p: DVec3) -> Vec<DVec2> {
        let (lo, hi) = self.range();
        let mut n = counts.map(|count| (count * 2).max(6));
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
        all.into_iter().take(6).map(|(_, at)| at).collect()
    }

    /// Steps towards the place nearest to `p`, and says how far off it ends up. Gauss and Newton's way.
    fn walk(&self, p: DVec3, mut at: DVec2) -> (DVec2, f64) {
        let (lo, hi) = self.range();
        let mut miss = f64::MAX;
        for _ in 0..24 {
            let (q, a, b) = self.moving(at.x, at.y);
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
}

fn on_extrusion(curve: &Curve, along: DVec3, p: DVec3, near: Option<Place>) -> Place {
    let flat = |q: DVec3| q - along * q.dot(along);
    let u = curve.nearest(near.and_then(|n| n.u), start(curve, p), |q| flat(q).distance(flat(p)));
    Place::new(Some(u), (p - curve.at(u)).dot(along))
}

fn on_revolution(curve: &Curve, axis: &Frame, p: DVec3, near: Option<Place>) -> Place {
    // How far out from the axis, and how far along it.
    let around = |q: DVec3| {
        let l = axis.local(q);
        DVec2::new(l.truncate().length(), l.z)
    };
    let v = curve.nearest(near.map(|n| n.v), start(curve, p), |q| around(q).distance(around(p)));
    let turned = angle(axis.local(p).truncate()).zip(angle(axis.local(curve.at(v)).truncate()));
    Place::new(turned.map(|(a, b)| a - b), v)
}

/// Where to look first on a curve without ends.
fn start(curve: &Curve, p: DVec3) -> f64 {
    match curve {
        Curve::Line(at, along) => (p - *at).dot(*along),
        _ => 0.0,
    }
}
