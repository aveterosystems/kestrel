//! Which kind a symbol is, and in which style it is drawn.
//!
//! Lines may be cut up, joined or drawn twice, in any order and of any width, as long as they cover the same places.

use std::borrow::Cow;

use ecad_model::*;

use super::{
    SymbolStyle,
    kinds::{KINDS, Kind, Marks, Pin},
    measured,
    strokes::{Form, Stroke},
};

/// How far something may be from where it should be: a little over a mil, which old files are rounded to.
pub(super) const TOLERANCE: f64 = 30_000.0;
/// The widest gap in a line that has gaps.
const GAP: f64 = 600_000.0;

/// What a symbol turned out to be.
pub(super) struct Found {
    pub kind: Cow<'static, Kind>,
    pub style: SymbolStyle,
    /// Whether each shape is part of the body, through all units in order.
    pub is_body: Vec<bool>,
}

impl Found {
    /// The body it has in a style.
    pub(super) fn body(&self, style: SymbolStyle) -> &[Stroke] {
        &self.kind.bodies[usize::from(style == SymbolStyle::American)]
    }
}

/// `None` for a symbol that is not drawn just like one of the kinds.
pub(super) fn find(def: &SymbolDef) -> Option<Found> {
    // One with several units or bodies has no counterpart, and neither has a power symbol.
    if def.power || def.units.iter().any(|unit| unit.unit > 1 || unit.body > 1) {
        return None;
    }
    let reference = ecad_nets::property(&def.properties, "Reference")?;
    let shapes: Vec<Vec<Part>> = def
        .units
        .iter()
        .flat_map(|u| &u.shapes)
        .map(parts)
        .collect::<Option<_>>()?;
    let texts = def
        .units
        .iter()
        .flat_map(|u| &u.texts)
        .filter(|text| text.visible)
        .count();
    let known = KINDS
        .iter()
        .filter(|kind| reference.starts_with(|c| kind.letters.contains(c)) && has_pins(def, kind));
    known
        .map(Cow::Borrowed)
        .find_map(|kind| drawn_as(kind, &shapes, texts))
        .or_else(|| drawn_as(Cow::Owned(measured::kind(def, reference, &shapes)?), &shapes, texts))
}

/// The style a symbol is drawn in, if it is of this kind.
fn drawn_as(kind: Cow<'static, Kind>, shapes: &[Vec<Part>], texts: usize) -> Option<Found> {
    let styles = [SymbolStyle::European, SymbolStyle::American];
    let (style, is_body) = kind.bodies.iter().zip(styles).find_map(|(body, style)| {
        let is_body = body_of(shapes, body)?;
        let marks = shapes
            .iter()
            .zip(&is_body)
            .filter(|(_, is)| !**is)
            .flat_map(|(parts, _)| parts);
        same_marks(&summary(marks, texts), &kind.marks).then_some((style, is_body))
    })?;
    Some(Found { kind, style, is_body })
}

fn has_pins(def: &SymbolDef, kind: &Kind) -> bool {
    let pins = || def.units.iter().flat_map(|unit| &unit.pins);
    let once = |known: &Pin| pins().filter(|pin| known.is(pin)).count() == 1;
    pins().count() == kind.pins.len() && kind.pins.iter().all(once)
}

/// A piece of a shape, and whether that is filled with the colour of its line.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub line: Line,
    pub filled: bool,
    dashed: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Line {
    Straight(Point, Point),
    Arc(Arc3),
    Circle(Point, Nm),
}

/// `None` when someone chose colours or a line style for it, or it is of a kind that no body has.
fn parts(shape: &SchShape) -> Option<Vec<Part>> {
    let filled = match shape.fill {
        SchFill::None | SchFill::Background => false,
        SchFill::Outline => true,
        SchFill::Colour(_) | SchFill::Pattern(_) => return None,
    };
    let dashed = match shape.style {
        LineStyle::Solid => false,
        LineStyle::Dash => true,
        _ => return None,
    };
    if shape.colour.is_some() || shape.width < 0 {
        return None;
    }
    let lines = match &shape.kind {
        ShapeKind::Line { start, end } => vec![Line::Straight(*start, *end)],
        ShapeKind::Arc(arc) => vec![Line::Arc(*arc)],
        ShapeKind::Circle { centre, radius } => vec![Line::Circle(*centre, *radius)],
        ShapeKind::Rect { a, b, radius: 0 } => sides(*a, *b).to_vec(),
        ShapeKind::Polygon(rings) => {
            let pairs = rings.iter().flat_map(|ring| ring.windows(2));
            pairs.map(|pair| Line::Straight(pair[0], pair[1])).collect()
        }
        ShapeKind::Rect { .. } | ShapeKind::Bezier(_) => return None,
    };
    let parts = lines.into_iter().map(|line| Part { line, filled, dashed });
    // A line to where it already is draws nothing.
    let parts = parts.filter(|part| !matches!(part.line, Line::Straight(a, b) if a == b));
    Some(parts.collect())
}

fn sides(a: Point, b: Point) -> [Line; 4] {
    let (c, d) = (Point::new(b.x, a.y), Point::new(a.x, b.y));
    [(a, c), (c, b), (b, d), (d, a)].map(|(from, to)| Line::Straight(from, to))
}

/// A piece of a body as it should be.
struct Wanted {
    line: Line,
    filled: bool,
    gaps: bool,
}

fn wanted(stroke: &Stroke) -> Vec<Wanted> {
    let (lines, filled, gaps) = match &stroke.form {
        Form::Path(points) => {
            let lines = points.windows(2).map(|pair| Line::Straight(pair[0], pair[1]));
            (lines.collect(), false, false)
        }
        &Form::Link(from, to) => (vec![Line::Straight(from, to)], false, true),
        &Form::Curve(arc) => (vec![Line::Arc(arc)], false, false),
        &Form::Ring(centre, radius) => (vec![Line::Circle(centre, radius)], false, false),
        &Form::Box(a, b, filled) => (sides(a, b).to_vec(), filled, false),
    };
    let lines = lines
        .into_iter()
        .filter(|line| !matches!(line, Line::Straight(a, b) if a == b));
    lines.map(|line| Wanted { line, filled, gaps }).collect()
}

/// Which shapes make up a body, if all of it is there.
fn body_of(shapes: &[Vec<Part>], body: &[Stroke]) -> Option<Vec<bool>> {
    let body: Vec<Wanted> = body.iter().flat_map(wanted).collect();
    let is_body = |shape: &Vec<Part>| shape.iter().all(|part| body.iter().any(|w| w.holds(part)));
    let is_body: Vec<bool> = shapes.iter().map(is_body).collect();
    let own: Vec<&Part> = shapes
        .iter()
        .zip(&is_body)
        .filter(|(_, is)| **is)
        .flat_map(|(s, _)| s)
        .collect();
    body.iter().all(|w| w.is_covered_by(&own)).then_some(is_body)
}

impl Wanted {
    /// Whether a part of a shape lies along this piece.
    fn holds(&self, part: &Part) -> bool {
        if self.filled != part.filled || (part.dashed && !self.gaps) {
            return false;
        }
        match (self.line, part.line) {
            (Line::Straight(a, b), Line::Straight(c, d)) => [c, d].iter().all(|&p| along(a, b, p).is_some()),
            (Line::Arc(a), Line::Arc(b)) => {
                let near = |a: Point, b: Point| a.distance(b) <= TOLERANCE;
                let ends =
                    (near(a.start, b.start) && near(a.end, b.end)) || (near(a.start, b.end) && near(a.end, b.start));
                ends && near(a.mid, b.mid)
            }
            (Line::Circle(a, r), Line::Circle(b, s)) => a.distance(b) <= TOLERANCE && (r - s).abs() as f64 <= TOLERANCE,
            _ => false,
        }
    }

    fn is_covered_by(&self, parts: &[&Part]) -> bool {
        let mut own = parts.iter().filter(|part| self.holds(part));
        let Line::Straight(a, b) = self.line else {
            return own.next().is_some();
        };
        let mut spans: Vec<(f64, f64)> = own
            .filter_map(|part| match part.line {
                Line::Straight(c, d) => along(a, b, c).zip(along(a, b, d)),
                _ => None,
            })
            .map(|(from, to)| (from.min(to), from.max(to)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach: Option<f64> = None;
        for (from, to) in spans {
            let gap = if self.gaps && reach.is_some() { GAP } else { TOLERANCE };
            if from - reach.unwrap_or(0.0) > gap {
                return false;
            }
            reach = Some(reach.unwrap_or(0.0).max(to));
        }
        reach.is_some_and(|reach| a.distance(b) - reach <= TOLERANCE)
    }
}

/// How far along the line from `a` to `b` a point is, or `None` when it is not on it.
fn along(a: Point, b: Point, p: Point) -> Option<f64> {
    let length = a.distance(b);
    let (line, to) = (b - a, p - a);
    let dot = (line.x as f64 * to.x as f64 + line.y as f64 * to.y as f64) / length;
    let off = (line.x as f64 * to.y as f64 - line.y as f64 * to.x as f64) / length;
    (off.abs() <= TOLERANCE && dot >= -TOLERANCE && dot <= length + TOLERANCE).then_some(dot)
}

pub(super) fn summary<'a>(parts: impl Iterator<Item = &'a Part>, texts: usize) -> Marks {
    let mut marks = Marks { texts, ..Marks::NONE };
    for part in parts {
        let area = match part.line {
            Line::Straight(a, b) => {
                marks.lines += 1;
                Rect::around([a, b])
            }
            Line::Arc(arc) => {
                marks.arcs += 1;
                Rect::around([arc.start, arc.mid, arc.end])
            }
            Line::Circle(centre, radius) => {
                marks.circles += 1;
                Rect::around([centre]).grown(radius)
            }
        };
        marks.area = marks.area.union(area);
    }
    marks
}

fn same_marks(a: &Marks, b: &Marks) -> bool {
    let counts = |m: &Marks| [m.lines, m.arcs, m.circles, m.texts];
    let near = |a: Point, b: Point| a.distance(b) <= TOLERANCE;
    counts(a) == counts(b)
        && a.area.is_empty() == b.area.is_empty()
        && (a.area.is_empty() || (near(a.area.min, b.area.min) && near(a.area.max, b.area.max)))
}
