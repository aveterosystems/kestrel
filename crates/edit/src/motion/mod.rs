//! Moving, turning and turning over whatever a board holds, by KiCad's rules.
//!
//! `mod` holds the motion itself and what it does to copper and drawings, `sides` which layer is opposite
//! which, `text` how texts stay readable, `part` what becomes of the insides of a part, and `looks` what
//! becomes of pads and vias that differ from one side to the other. `dimension` moves what a dimension measures.

mod dimension;
mod looks;
mod part;
mod sides;
mod text;

use ecad_model::*;

pub(crate) use dimension::move_dimension;
pub(crate) use part::move_part;
pub use part::part_at;
pub(crate) use sides::Sides;
pub(crate) use text::{move_part_text, move_text};

/// How far a line that stands in for a rounded corner may be from it, as KiCad has it.
const CURVE: Nm = 5_000;

/// Something that happens to items as a whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    Shift(Point),
    /// Anticlockwise, in degrees.
    Turn {
        about: Point,
        angle: f64,
    },
    /// To the other side of the board, over the upright line through this point.
    Over(Point),
}

impl Motion {
    pub fn point(self, p: Point) -> Point {
        match self {
            Self::Shift(by) => p + by,
            Self::Turn { about, angle } => (p - about).rotated(angle) + about,
            Self::Over(about) => Point::new(2 * about.x - p.x, p.y),
        }
    }

    /// What an angle on the board becomes.
    pub fn angle(self, angle: f64) -> f64 {
        match self {
            Self::Shift(_) => angle,
            Self::Turn { angle: by, .. } => tidy(angle + by),
            Self::Over(_) => -angle,
        }
    }

    pub fn is_over(self) -> bool {
        matches!(self, Self::Over(_))
    }

    fn layer(self, layer: LayerId, sides: &Sides) -> LayerId {
        if self.is_over() { sides.opposite(layer) } else { layer }
    }

    fn layers(self, layers: LayerSet, sides: &Sides) -> LayerSet {
        layers.iter().map(|l| self.layer(l, sides)).collect()
    }

    fn arc(self, arc: Arc3) -> Arc3 {
        Arc3 {
            start: self.point(arc.start),
            mid: self.point(arc.mid),
            end: self.point(arc.end),
        }
    }

    fn polygon(self, polygon: &mut Polygon) {
        polygon.iter_mut().flatten().for_each(|p| *p = self.point(*p));
    }
}

/// Without the noise that adding angles leaves far behind the digits a file has.
fn tidy(angle: f64) -> f64 {
    // Adding zero turns minus zero into zero.
    (angle * 1e9).round() / 1e9 + 0.0
}

/// From above -180 to 180, as KiCad keeps the angle of a part.
fn half_turn(angle: f64) -> f64 {
    let a = tidy(angle).rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

pub(crate) fn move_track(t: &mut Track, motion: Motion, sides: &Sides) {
    t.shape = match t.shape {
        TrackShape::Line { start, end } => TrackShape::Line {
            start: motion.point(start),
            end: motion.point(end),
        },
        TrackShape::Arc(arc) => TrackShape::Arc(motion.arc(arc)),
    };
    t.layer = motion.layer(t.layer, sides);
}

pub(crate) fn move_via(v: &mut Via, motion: Motion, sides: &Sides) {
    v.at = motion.point(v.at);
    if !motion.is_over() {
        return;
    }
    looks::swap_sizes(v, sides);
    v.cover = v.cover.turned_over();
    looks::turn_machining_over(&mut v.machining, sides);
    v.pads = motion.layers(v.pads, sides);
    if v.kind != ViaKind::Through {
        v.span = (sides.opposite(v.span.1), sides.opposite(v.span.0));
    }
}

pub(crate) fn move_zone(z: &mut Zone, motion: Motion, sides: &Sides) {
    motion.polygon(&mut z.outline);
    z.layers = motion.layers(z.layers, sides);
    for fill in &mut z.fills {
        fill.outline.iter_mut().for_each(|p| *p = motion.point(*p));
        fill.layer = motion.layer(fill.layer, sides);
    }
    if let PourStyle::Hatched(hatch) = &mut z.pour.style {
        hatch.offsets = hatch
            .offsets
            .iter()
            .map(|(&l, &at)| (motion.layer(l, sides), at))
            .collect();
    }
}

pub(crate) fn move_shape(s: &mut Shape, motion: Motion, sides: &Sides) {
    if let (Motion::Turn { angle, .. }, ShapeKind::Rect { a, b, radius }) = (motion, &s.kind)
        && angle % 90.0 != 0.0
    {
        s.kind = ShapeKind::Polygon(vec![box_outline(*a, *b, *radius)]);
    }
    let point = |p: &mut Point| *p = motion.point(*p);
    match &mut s.kind {
        ShapeKind::Line { start, end } => [start, end].into_iter().for_each(point),
        ShapeKind::Arc(arc) => *arc = motion.arc(*arc),
        ShapeKind::Circle { centre, .. } => point(centre),
        ShapeKind::Rect { a, b, .. } => [a, b].into_iter().for_each(point),
        ShapeKind::Polygon(polygon) => motion.polygon(polygon),
        ShapeKind::Bezier(points) => points.iter_mut().for_each(point),
    }
    s.layer = motion.layer(s.layer, sides);
}

/// The corners of a box, with rounded ones as short lines. Only an upright box can be a box in a file.
fn box_outline(a: Point, b: Point, radius: Nm) -> Vec<Point> {
    let r = Rect::around([a, b]);
    let (low, high) = (r.min, r.max);
    let radius = radius.min((high.x - low.x) / 2).min((high.y - low.y) / 2);
    if radius <= 0 {
        return vec![low, Point::new(high.x, low.y), high, Point::new(low.x, high.y)];
    }
    let slant = (radius as f64 * std::f64::consts::FRAC_1_SQRT_2).round() as Nm;
    let (inner_low, inner_high) = (low + Point::new(radius, radius), high - Point::new(radius, radius));
    // Each corner goes clockwise, from the way it is entered to the way it is left.
    let corners = [
        (inner_low, Point::new(-1, 0), Point::new(0, -1)),
        (
            Point::new(inner_high.x, inner_low.y),
            Point::new(0, -1),
            Point::new(1, 0),
        ),
        (inner_high, Point::new(1, 0), Point::new(0, 1)),
        (
            Point::new(inner_low.x, inner_high.y),
            Point::new(0, 1),
            Point::new(-1, 0),
        ),
    ];
    let arc = |(centre, from, to): (Point, Point, Point)| {
        let along = |d: Point, by: Nm| Point::new(d.x * by, d.y * by);
        Arc3 {
            start: centre + along(from, radius),
            mid: centre + along(from + to, slant),
            end: centre + along(to, radius),
        }
        .flatten(CURVE)
    };
    let mut outline: Vec<Point> = corners.into_iter().flat_map(arc).collect();
    outline.dedup();
    outline
}

#[cfg(test)]
mod tests;
