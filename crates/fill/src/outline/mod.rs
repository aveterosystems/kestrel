//! The closed outlines of round and straight shapes, grown by a clearance.
//!
//! Curves become short straight lines that lie outside the real curve, so that copper kept off
//! the outline is never too close to the real thing.
//!
//! - `curve`: how many lines a curve needs, circles and rings
//! - `stroke`: lines and arcs with round ends
//! - `corners`: boxes, trapezoids, and boxes with round or cut corners

mod corners;
mod curve;
mod stroke;
#[cfg(test)]
mod tests;

pub(crate) use corners::{BoxShape, grown_box, grown_trapezoid};
pub(crate) use curve::{circle, circle_inside, segments, segments_of_turn};
pub(crate) use stroke::{arc_stroke, line_stroke};

use ecad_model::{Nm, Point};

/// A closed line. The last point joins the first.
pub(crate) type Ring = Vec<Point>;

/// How far a flattened curve may stray from the real one.
pub(crate) const TOLERANCE: Nm = 5_000;

pub(crate) fn point(x: f64, y: f64) -> Point {
    Point::new(x.round() as Nm, y.round() as Nm)
}
