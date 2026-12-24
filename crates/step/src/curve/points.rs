//! As few places along a curve as keep the lines between them close to it.

use std::f64::consts::TAU;

use super::Curve;
use crate::spline::Knots;

/// The most corners a full turn gets, and the fewest.
const TURN: (f64, f64) = (8.0, 96.0);

/// The angle between corners so that a chord strays no more than `tolerance` from a circle.
pub fn step(radius: f64, tolerance: f64) -> f64 {
    let a = 2.0 * (1.0 - (tolerance / radius.max(1e-12)).min(1.0)).acos();
    a.clamp(TAU / TURN.1, TAU / TURN.0)
}

impl Curve {
    /// Places along the part from `a` to `b`. A turn is as fine as its size asks for.
    pub fn points(&self, a: f64, b: f64, tolerance: f64) -> Vec<f64> {
        match self {
            Self::Line(..) => vec![a, b],
            Self::Ellipse(_, x, y) => {
                let count = ((b - a).abs() / step(x.max(*y), tolerance) - 1e-6).ceil().max(1.0) as usize;
                (0..=count).map(|i| a + (b - a) * i as f64 / count as f64).collect()
            }
            Self::Spline(knots, _) => {
                let mut out = self.spline_points(knots, a.min(b), a.max(b), tolerance);
                if a > b {
                    out.reverse();
                }
                out
            }
        }
    }

    fn spline_points(&self, knots: &Knots, lo: f64, hi: f64, tolerance: f64) -> Vec<f64> {
        let inside = |t: &f64| *t > lo + 1e-9 * (hi - lo) && *t < hi - 1e-9 * (hi - lo);
        let mut at = vec![lo];
        at.extend(knots.spans().into_iter().filter(inside));
        at.push(hi);
        let depth = if knots.degree == 1 { 0 } else { 6 };
        let mut out = vec![lo];
        for w in at.windows(2) {
            self.split(w[0], w[1], tolerance, depth, &mut out);
        }
        out
    }

    /// Halves the part from `a` to `b` until it is as good as straight, at most `depth` times.
    fn split(&self, a: f64, b: f64, tolerance: f64, depth: usize, out: &mut Vec<f64>) {
        let (p, q) = (self.at(a), self.at(b));
        let stray = |t: f64| {
            let (d, r) = (q - p, self.at(a + (b - a) * t) - p);
            (r - d * (r.dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0)).length()
        };
        if depth > 0 && [0.25, 0.5, 0.75].into_iter().any(|t| stray(t) > tolerance) {
            let mid = (a + b) / 2.0;
            self.split(a, mid, tolerance, depth - 1, out);
            self.split(mid, b, tolerance, depth - 1, out);
        } else {
            out.push(b);
        }
    }
}
