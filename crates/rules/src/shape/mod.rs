//! The exact outlines of things on a board, and how far they are from each other.
//!
//! An [`Outline`] is a few [`Part`]s: points, lines, arcs and areas with a round brush run along
//! them, so a track is a line and a round pad is a point. Nothing is turned into polygons that is
//! not one already.
//!
//! - `area`: polygons, with a tree over their sides so that the largest zones are quick to ask
//! - `distance`: the shortest way between two bare points, lines, arcs and areas
//! - `items`: the outlines of tracks, vias, pads, drawings and zones
//! - `pads`: the shapes of pads and their holes
//! - `rings`: closed outlines from loose lines, for board edges and courtyards
//! - `text`: the outlines of texts

mod area;
mod distance;
mod items;
mod pads;
mod rings;
#[cfg(test)]
mod tests;
mod text;

pub use area::{Area, Side, twice_area};
pub use distance::{Near, crossing};
pub use items::{drawing, milled, of_zone_layer, outline, track, via};
pub use pads::{hole, pad, pad_centre};
pub use rings::{RingFault, RingFaultKind, Rings, close};
pub(crate) use text::strokes;
pub use text::{DrawText, Strokes};

use std::sync::Arc;

use ecad_model::{Arc3, Nm, Point, Rect, Sweep};

/// The middle of a part, before the brush is run along it.
#[derive(Clone, Debug)]
pub enum Core {
    Point(Point),
    Line(Point, Point),
    Arc(Arc3, Sweep),
    Area(Arc<Area>),
}

/// Everything within `radius` of a point, line, arc or area.
#[derive(Clone, Debug)]
pub struct Part {
    pub core: Core,
    pub radius: f64,
}

impl Part {
    pub fn new(core: Core, radius: f64) -> Self {
        Self { core, radius }
    }

    /// Three points on a line are a line.
    pub fn arc(arc: Arc3, radius: f64) -> Self {
        let core = match arc.sweep() {
            Some(sweep) => Core::Arc(arc, sweep),
            None => Core::Line(arc.start, arc.end),
        };
        Self { core, radius }
    }

    pub fn area(rings: Vec<Vec<Point>>, radius: f64) -> Self {
        Self::new(Core::Area(Arc::new(Area::new(rings))), radius)
    }

    /// The shortest way to `other` if it is below `limit`. Things that overlap are 0 apart.
    pub fn nearest(&self, other: &Self, limit: f64) -> Option<Near> {
        distance::between(self, other, limit)
    }

    pub fn is_inside(&self, area: &Area) -> bool {
        distance::encloses(area, self)
    }

    pub fn bounds(&self) -> Rect {
        let core = match &self.core {
            Core::Point(p) => Rect::around([*p]),
            Core::Line(a, b) => Rect::around([*a, *b]),
            Core::Arc(arc, sweep) => distance::arc_bounds(arc, sweep),
            Core::Area(area) => area.bounds(),
        };
        core.grown(self.radius.ceil() as Nm)
    }
}

/// What something looks like on one layer.
#[derive(Clone, Debug)]
pub struct Outline {
    pub parts: Vec<Part>,
    pub bounds: Rect,
}

impl Default for Outline {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Outline {
    pub fn new(parts: Vec<Part>) -> Self {
        let bounds = parts.iter().fold(Rect::EMPTY, |all, p| all.union(p.bounds()));
        Self { parts, bounds }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The same with a brush that is wider by `by` on every side.
    pub fn grown(&self, by: Nm) -> Self {
        let grown = |p: &Part| Part::new(p.core.clone(), (p.radius + by as f64).max(0.0));
        Self {
            parts: self.parts.iter().map(grown).collect(),
            bounds: self.bounds.grown(by),
        }
    }

    /// The shortest way to `other` if it is below `limit`. Things that overlap are 0 apart.
    pub fn nearest(&self, other: &Self, limit: f64) -> Option<Near> {
        if !self.may_reach(&other.bounds, limit) {
            return None;
        }
        let mut best: Option<Near> = None;
        for a in &self.parts {
            for b in &other.parts {
                let below = best.map_or(limit, |b| b.distance);
                if let Some(near) = distance::between(a, b, below) {
                    best = Some(near);
                }
            }
        }
        best
    }

    /// Whether the two overlap or touch.
    pub fn touches(&self, other: &Self) -> bool {
        self.nearest(other, 1.0).is_some_and(|n| n.distance <= 0.0)
    }

    pub fn contains(&self, p: Point) -> bool {
        let point = Part::new(Core::Point(p), 0.0);
        let inside = |part: &Part| distance::between(part, &point, 1.0).is_some_and(|n| n.distance <= 0.0);
        self.bounds.contains(p) && self.parts.iter().any(inside)
    }

    fn may_reach(&self, other: &Rect, limit: f64) -> bool {
        !self.is_empty() && limit > 0.0 && self.bounds.grown(limit.ceil() as Nm).intersects(other)
    }
}
