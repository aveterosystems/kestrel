//! Copper as plain solids, and whether two of them touch. Knows nothing of nets or layers.
//!
//! - `gap`: how far apart two strokes without width are, exactly, arcs included
//! - `drawn`: the solids of tracks, vias and drawn shapes
//! - `pads`: the solids of pads and their holes

mod drawn;
mod gap;
mod pads;
#[cfg(test)]
mod tests;

use ecad_model::{Point, Polygon, Rect};

pub(crate) use drawn::{shape, track};
pub(crate) use gap::{Bow, Stroke, meet, meeting, nearest_on_line};
pub(crate) use pads::{centre as pad_centre, copper as pad, hole as pad_hole};

/// A line, arc or filled outline, and everything closer to it than `radius`.
#[derive(Clone, Debug)]
pub(crate) struct Solid {
    pub core: Core,
    pub radius: f64,
    pub bounds: Rect,
}

#[derive(Clone, Debug)]
pub(crate) enum Core {
    Stroke(Stroke),
    /// Filled where a line to the outside crosses an odd number of edges, so holes stay open.
    Area(Polygon),
}

impl Solid {
    pub fn stroke(stroke: Stroke, radius: f64) -> Self {
        Self {
            bounds: stroke.bounds().grown(radius.ceil() as i64),
            core: Core::Stroke(stroke),
            radius,
        }
    }

    pub fn line(a: Point, b: Point, radius: f64) -> Self {
        Self::stroke(Stroke::Line(a, b), radius)
    }

    pub fn disc(centre: Point, radius: f64) -> Self {
        Self::line(centre, centre, radius)
    }

    pub fn area(rings: Polygon, radius: f64) -> Self {
        Self {
            bounds: Rect::around(rings.iter().flatten().copied()).grown(radius.ceil() as i64),
            core: Core::Area(rings),
            radius,
        }
    }

    /// Whether the two overlap or share a point. As in KiCad, two rounded edges that only just
    /// meet do not count.
    pub fn touches(&self, other: &Self) -> bool {
        self.bounds.intersects(&other.bounds)
            && (self.core.holds_start_of(&other.core)
                || other.core.holds_start_of(&self.core)
                || self
                    .core
                    .any_stroke(|a| other.core.any_stroke(|b| close(a, b, self.radius + other.radius))))
    }

    /// How far it is to another one, zero when they overlap.
    pub fn gap(&self, other: &Self) -> f64 {
        if self.touches(other) {
            return 0.0;
        }
        let mut least = f64::MAX;
        self.core.any_stroke(|a| {
            other.core.any_stroke(|b| {
                least = least.min(a.gap(b));
                false
            })
        });
        (least - self.radius - other.radius).max(0.0)
    }

    /// Whether the solid comes within `reach` of a line without width.
    pub fn touches_line(&self, a: Point, b: Point) -> bool {
        self.core.any_stroke(|s| close(s, Stroke::Line(a, b), self.radius))
    }
}

fn close(a: Stroke, b: Stroke, reach: f64) -> bool {
    // Files round to a nanometre, so an overlap this small says nothing. Copper poured right up to
    // the wall of a hole is not joined to it.
    const ROUNDING: f64 = 2.0;
    let gap = a.gap(b);
    gap == 0.0 || gap + ROUNDING < reach
}

impl Core {
    /// Any one point of it.
    pub fn start(&self) -> Option<Point> {
        match self {
            Self::Stroke(s) => Some(s.ends().0),
            Self::Area(rings) => rings.iter().flatten().next().copied(),
        }
    }

    pub fn holds(&self, p: Point) -> bool {
        match self {
            Self::Stroke(_) => false,
            Self::Area(rings) => rings.iter().fold(false, |odd, r| odd ^ inside(p, edges(r))),
        }
    }

    fn holds_start_of(&self, other: &Self) -> bool {
        matches!(self, Self::Area(_)) && other.start().is_some_and(|p| self.holds(p))
    }

    /// Whether `wanted` accepts any line or arc of it.
    pub fn any_stroke(&self, mut wanted: impl FnMut(Stroke) -> bool) -> bool {
        match self {
            Self::Stroke(s) => wanted(*s),
            Self::Area(rings) => rings
                .iter()
                .flat_map(|r| edges(r))
                .any(|(a, b)| wanted(Stroke::Line(a, b))),
        }
    }
}

/// Consecutive pairs of a ring, the closing one included.
pub(crate) fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let next = ring.iter().skip(1).chain(ring.first());
    ring.iter().copied().zip(next.copied())
}

/// Whether a line from `p` to the far right crosses an odd number of `edges`.
pub(crate) fn inside(p: Point, edges: impl Iterator<Item = (Point, Point)>) -> bool {
    edges.fold(false, |odd, (a, b)| {
        if (a.y > p.y) == (b.y > p.y) {
            return odd;
        }
        // The edge is right of the point when the point is on the side of it that the edge climbs from.
        let turn = (b.x - a.x) as i128 * (p.y - a.y) as i128 - (p.x - a.x) as i128 * (b.y - a.y) as i128;
        odd ^ if b.y > a.y { turn > 0 } else { turn < 0 }
    })
}
