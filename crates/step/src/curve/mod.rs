//! The curves that edges lie on, each with one parameter.
//!
//! `reading` takes them from the file, `nearest` finds places on them, and `points` picks as many
//! as it takes to draw them.

mod nearest;
mod points;
mod reading;

use std::f64::consts::TAU;

use glam::{DVec3, DVec4};

use crate::frame::Frame;
use crate::spline::{Knots, divide};

pub use points::step;

/// A curve without its ends.
#[derive(Clone, Debug)]
pub enum Curve {
    /// A point on it, and its direction.
    Line(DVec3, DVec3),
    /// A circle when both radii are the same.
    Ellipse(Frame, f64, f64),
    /// Control points times their weight, with the weight last.
    Spline(Knots, Vec<DVec4>),
}

impl Curve {
    /// The point at a parameter.
    pub fn at(&self, t: f64) -> DVec3 {
        self.both(t).0
    }

    /// The point and the slope.
    pub fn both(&self, t: f64) -> (DVec3, DVec3) {
        match self {
            Self::Line(at, dir) => (*at + *dir * t, *dir),
            Self::Ellipse(f, a, b) => {
                let (s, c) = t.sin_cos();
                (f.out(a * c, b * s, 0.0), f.y * (b * c) - f.x * (a * s))
            }
            Self::Spline(knots, points) => {
                let (first, [n, slope]) = knots.weigh(t);
                let sum = |by: &[f64]| {
                    let near = &points[first..=first + knots.degree];
                    near.iter().zip(by).fold(DVec4::ZERO, |s, (p, w)| s + *p * *w)
                };
                divide(sum(&n), sum(&slope))
            }
        }
    }

    /// Where the parameter starts and ends. A line has no ends.
    pub fn range(&self) -> Option<(f64, f64)> {
        match self {
            Self::Line(..) => None,
            Self::Ellipse(..) => Some((0.0, TAU)),
            Self::Spline(k, _) => Some(k.range()),
        }
    }

    /// Whether it comes back to where it started.
    pub fn closed(&self) -> bool {
        match self {
            Self::Line(..) => false,
            Self::Ellipse(..) => true,
            Self::Spline(k, _) => {
                let (lo, hi) = k.range();
                self.at(lo).distance(self.at(hi)) < 1e-6
            }
        }
    }
}
