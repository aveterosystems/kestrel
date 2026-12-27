//! Dimensions, as the lines, arrows and texts KiCad draws for them.
//!
//! Ported from KiCad's `pcbnew/pcb_dimension.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use crate::Line;
use crate::text_frame::{Outline, TextFrame};

/// Half the angle between the two strokes of an arrow head.
const ARROW_ANGLE: f64 = 27.5;

/// What is on the board of a dimension.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub shapes: Vec<Shape>,
    pub text: Option<Text>,
}

/// The lines, the arrows and the text of a dimension, all with the number `src`.
pub fn drawn(dimension: &Dimension, src: Source) -> Drawn {
    let around = dimension.text.as_ref().map(|text| text_frame(dimension, text));
    let border = around
        .as_ref()
        .filter(|_| dimension.text.as_ref().is_some_and(|text| !text.text.is_empty()));
    let border = border.and_then(|around| border_of(dimension, around));
    let lines = lines(dimension, around.as_ref()).into_iter();
    let kinds = lines.map(|(start, end)| ShapeKind::Line { start, end }).chain(border);
    let shape = |kind| Shape {
        kind,
        width: dimension.style.line_width,
        style: LineStyle::default(),
        fill: Fill::None,
        layer: dimension.layer,
        net: NetId::NONE,
        src,
    };
    Drawn {
        shapes: kinds.map(shape).collect(),
        text: dimension.text.clone().map(|text| Text { src, ..text }),
    }
}

/// What the lines keep out of, for its text.
fn text_frame(dimension: &Dimension, text: &Text) -> TextFrame {
    let pen = ecad_text::pen(&text.style);
    let more = match dimension.kind {
        DimensionKind::Aligned => -pen,
        DimensionKind::Leader { .. } => 2 * pen,
        _ => pen,
    };
    let around = TextFrame::around(text, more);
    match dimension.kind {
        DimensionKind::Leader {
            frame: TextBorder::Circle,
        } => around.rounded(pen),
        _ => around,
    }
}

fn border_of(dimension: &Dimension, around: &TextFrame) -> Option<ShapeKind> {
    let DimensionKind::Leader { frame } = dimension.kind else {
        return None;
    };
    match (frame, &around.outline) {
        (TextBorder::Circle, Outline::Circle { radius }) => Some(ShapeKind::Circle {
            centre: around.centre,
            radius: radius.round() as Nm,
        }),
        (TextBorder::Box, _) => Some(ShapeKind::Polygon(vec![around.corners()])),
        _ => None,
    }
}

fn lines(dimension: &Dimension, around: Option<&TextFrame>) -> Vec<Line> {
    let Dimension { start, end, style, .. } = dimension;
    let (start, end) = (*start, *end);
    let outside = |line| around.map_or_else(|| vec![line], |around| around.outside(line));
    match dimension.kind {
        DimensionKind::Aligned | DimensionKind::Orthogonal { .. } => crossbar_lines(dimension, outside),
        DimensionKind::Centre => cross(start, end - start).to_vec(),
        DimensionKind::Radial { on } => {
            let mut lines = cross(start, Point::new(0, style.arrow)).to_vec();
            let radial = resized(end - start, on as f64);
            lines.extend(outside((end, end + radial)));
            let text = dimension.text.iter();
            lines.extend(text.flat_map(|text| outside((end + radial, text.at))));
            lines.extend(arrow_head(style, end, radial));
            lines
        }
        DimensionKind::Leader { .. } => {
            let tip = start + resized(end - start, style.gap as f64);
            let reached = |line: Line| around.map_or(Some(line.1), |around| around.reached(line));
            let bend = reached((start, end)).unwrap_or(end);
            let mut lines = vec![(tip, bend)];
            lines.extend(arrow_head(style, tip, end - start));
            let to_text = dimension.text.as_ref().and_then(|text| reached((end, text.at)));
            lines.extend(to_text.filter(|_| bend == end).map(|to| (end, to)));
            lines
        }
    }
}

/// Lines from the measured places to just past the crossbar, the crossbar, and its arrows.
fn crossbar_lines(dimension: &Dimension, outside: impl Fn(Line) -> Vec<Line>) -> Vec<Line> {
    let style = &dimension.style;
    let (square, bar) = crossbar(dimension);
    let extension = |from: Point, to: Point| {
        let way = to - from;
        let length = Point::ZERO.distance(way);
        let way = if length == 0.0 { square } else { way };
        (
            from + resized(way, style.gap as f64),
            from + resized(way, length + style.past as f64),
        )
    };
    let mut lines = vec![extension(dimension.start, bar.0), extension(dimension.end, bar.1)];
    lines.extend(outside(bar));
    let along = bar.1 - bar.0;
    let along = if style.is_inward { -along } else { along };
    for (tip, along) in [(bar.0, along), (bar.1, -along)] {
        if style.is_inward {
            lines.push((tip, tip + resized(along, 2.0 * style.arrow as f64)));
        }
        lines.extend(arrow_head(style, tip, along));
    }
    lines
}

/// Which way lines go from a place that is on the crossbar already, and the crossbar itself. One that is level or
/// upright has no lines there.
pub(crate) fn crossbar(dimension: &Dimension) -> (Point, Line) {
    let Dimension { start, end, height, .. } = *dimension;
    match dimension.kind {
        DimensionKind::Orthogonal { is_upright: true } => {
            let x = start.x + height;
            (Point::ZERO, (Point::new(x, start.y), Point::new(x, end.y)))
        }
        DimensionKind::Orthogonal { is_upright: false } => {
            let y = start.y + height;
            (Point::ZERO, (Point::new(start.x, y), Point::new(end.x, y)))
        }
        _ => {
            let along = end - start;
            let square = if height > 0 {
                Point::new(-along.y, along.x)
            } else {
                Point::new(along.y, -along.x)
            };
            let away = resized(square, height.abs() as f64);
            (square, (start + away, end + away))
        }
    }
}

/// The head points at `tip`. `along` is the way its strokes run from there.
fn arrow_head(style: &DimensionStyle, tip: Point, along: Point) -> [Line; 2] {
    let stroke = resized(along, style.arrow as f64);
    [ARROW_ANGLE, -ARROW_ANGLE].map(|angle| (tip, tip + stroke.rotated(angle)))
}

/// How far lines go past the crossbar where nothing says so, which is as far as the arrows are wide.
pub fn usual_past(arrow: Nm) -> Nm {
    (arrow as f64 * ARROW_ANGLE.to_radians().sin()) as Nm
}

fn cross(centre: Point, arm: Point) -> [Line; 2] {
    [arm, arm.rotated(90.0)].map(|arm| (centre - arm, centre + arm))
}

/// `v` in its own direction, but `length` long.
pub(crate) fn resized(v: Point, length: f64) -> Point {
    let now = Point::ZERO.distance(v);
    if now == 0.0 {
        return Point::ZERO;
    }
    let by = length / now;
    Point::new((v.x as f64 * by).round() as Nm, (v.y as f64 * by).round() as Nm)
}
