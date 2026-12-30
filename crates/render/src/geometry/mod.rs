//! Board items as plain solids. Drawing, picking and lighting all start from these.
//!
//! - `measure`: how far a place is from a solid, how large it is, and what it touches
//! - `outline`: the edge of a solid as closed rings
//! - `pads`: the copper, openings and holes of pads
//! - `shapes`: drawn shapes, with their fill
//! - `strokes`: the lines a shape is drawn with, dashed or not
//! - `hatch`: areas filled with diagonal lines

mod hatch;
mod measure;
mod outline;
mod pads;
mod shapes;
mod strokes;
#[cfg(test)]
mod tests;

use ecad_model::*;

pub(crate) use hatch::hatch_lines;
pub(crate) use measure::{along, corners, edges, inside, line_distance};
pub(crate) use pads::{pad, pad_centre, pad_hole};
pub(crate) use shapes::shape;

/// How far a flattened curve may stray from the real one.
pub(crate) const TOLERANCE: Nm = 1000;

/// A filled shape. `r` is a radius: half the width of a line or arc, and the corners of a box.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// A line with round ends. With both ends in one place it is a disc.
    Line { a: Point, b: Point, r: f64 },
    /// A round-ended arc, `half` radians either side of `mid`, with y pointing down.
    Arc {
        c: Point,
        radius: f64,
        mid: f64,
        half: f64,
        r: f64,
        /// The arc runs from `mid + half` to `mid - half`.
        back: bool,
    },
    /// A box with round corners, turned by `angle` degrees.
    Box {
        c: Point,
        half: (f64, f64),
        r: f64,
        angle: f64,
    },
    /// A filled outline with holes.
    Poly(Polygon),
}

impl Solid {
    pub(crate) fn disc(c: Point, r: f64) -> Self {
        Self::Line { a: c, b: c, r }
    }

    /// The box that fills a rectangle.
    pub(crate) fn upright(area: &Rect) -> Self {
        let half = |a: Nm, b: Nm| (b - a) as f64 / 2.0;
        Self::Box {
            c: Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y)),
            half: (half(area.min.x, area.max.x), half(area.min.y, area.max.y)),
            r: 0.0,
            angle: 0.0,
        }
    }

    /// A drawn arc `r` to either side. One too wide for the graphics card becomes short lines.
    /// An arc through three places. One that is nearly straight comes as lines.
    pub fn arc(arc: &Arc3, r: f64) -> Vec<Self> {
        match arc.sweep() {
            // The graphics card works in 32 bits, and a circle this large has its middle out of reach.
            Some(s) if s.radius < 500.0 * MM as f64 => vec![Self::Arc {
                c: Point::new(s.cx.round() as Nm, s.cy.round() as Nm),
                radius: s.radius,
                mid: s.from + s.by / 2.0,
                half: s.by.abs() / 2.0,
                r,
                back: s.by < 0.0,
            }],
            _ => arc
                .flatten(TOLERANCE)
                .windows(2)
                .map(|w| Self::Line { a: w[0], b: w[1], r })
                .collect(),
        }
    }
}

/// The copper of a track.
pub(crate) fn track(t: &Track) -> Vec<Solid> {
    let r = t.width as f64 / 2.0;
    match t.shape {
        TrackShape::Line { start, end } => vec![Solid::Line { a: start, b: end, r }],
        TrackShape::Arc(arc) => Solid::arc(&arc, r),
    }
}

/// A place `x` and `y` away from `c`, on the nearest nanometre.
fn at(c: Point, x: f64, y: f64) -> Point {
    Point::new(c.x + x.round() as Nm, c.y + y.round() as Nm)
}
