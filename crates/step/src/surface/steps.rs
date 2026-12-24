//! How fine a surface has to be cut.

use glam::{DVec2, DVec3};

use super::Surface;
use crate::curve::step;

impl Surface {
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
