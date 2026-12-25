//! Dimensions, as the lines, arrows and texts KiCad draws for them.
//!
//! Ported from KiCad's `pcbnew/pcb_dimension.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Fill, MM, NetId, Nm, Point, Shape, ShapeKind, Text};

use super::dimension_text::{Outline, TextFrame};
use super::items::Items;
use super::reader::{Frame, Reader};
use crate::Node;
use crate::values::{first_length, first_raw, point};

/// Half the angle between the two strokes of an arrow head.
const ARROW_ANGLE: f64 = 27.5;

pub(super) type Line = (Point, Point);

/// What a dimension measures.
struct Measured<'a> {
    kind: &'a [u8],
    start: Point,
    end: Point,
    /// How far the crossbar is from the measured points. The sign says on which side.
    height: Nm,
    line_width: Nm,
}

/// How its arrows and the lines to the measured points are drawn.
struct Looks {
    arrow: Nm,
    /// What is left open next to a measured point.
    gap: Nm,
    /// How far lines go past the crossbar.
    past: Nm,
    /// Whether the arrows point inwards, from outside the measured points.
    inward: bool,
}

impl<'a> Reader<'a> {
    pub fn dimension(&self, node: Node<'a>, frame: &Frame, items: &mut Items<'a>) {
        let Some(layer) = self.layers.of_item(node.get("layer"), node, &mut items.notes) else {
            return;
        };
        let Some(measured) = Measured::read(node) else {
            items.notes.problem("a dimension without its two points", node);
            return;
        };
        let text = self.dimension_text(node, &measured, frame, items);
        let around = text.as_ref().map(|text| measured.text_frame(node, text));
        let Some(lines) = measured.lines(node, text.as_ref(), around.as_ref()) else {
            items.notes.unknown(node);
            return;
        };
        let border = around.filter(|_| text.as_ref().is_some_and(|text| !text.text.is_empty()));
        let border = border.and_then(|around| measured.border(node, &around));
        let local = |p| frame.local(p);
        let kinds = lines.into_iter().map(|(start, end)| ShapeKind::Line {
            start: local(start),
            end: local(end),
        });
        let border = border.map(|kind| match kind {
            ShapeKind::Circle { centre, radius } => ShapeKind::Circle {
                centre: local(centre),
                radius,
            },
            ShapeKind::Polygon(rings) => {
                ShapeKind::Polygon(rings.into_iter().map(|r| r.into_iter().map(local).collect()).collect())
            }
            kind => kind,
        });
        items.shapes.extend(kinds.chain(border).map(|kind| Shape {
            kind,
            width: measured.line_width,
            style: Default::default(),
            fill: Fill::None,
            layer,
            net: NetId::NONE,
            src: Some(node.id()),
        }));
        items.texts.extend(text.map(|text| Text {
            at: frame.local(text.at),
            ..text
        }));
    }

    /// Its text where it is on the board, even when the dimension is in a footprint.
    fn dimension_text(
        &self,
        node: Node<'a>,
        measured: &Measured,
        frame: &Frame,
        items: &mut Items<'a>,
    ) -> Option<Text> {
        let text = node.get("gr_text").filter(|_| measured.kind != b"center")?;
        let value = text.arg(0).map(|v| self.words(v)).unwrap_or_default();
        let on_board = Frame {
            in_footprint: false,
            ..*frame
        };
        let text = self.text(text, value, &on_board, &mut items.notes)?;
        Some(Text {
            src: Some(node.id()),
            ..text
        })
    }
}

impl<'a> Measured<'a> {
    fn read(node: Node<'a>) -> Option<Self> {
        let Some(kind) = node.get("type") else {
            return Self::read_old(node);
        };
        let (start, end) = two_points(node.get("pts")?)?;
        Some(Self {
            kind: first_raw(kind),
            start,
            end,
            height: length_in(node, "height").unwrap_or(0),
            line_width: node
                .get("style")
                .and_then(|style| length_in(style, "thickness"))
                .unwrap_or(MM / 5),
        })
    }

    /// KiCad 5 stored the lines it drew instead of what was measured.
    fn read_old(node: Node<'a>) -> Option<Self> {
        let ends = |key: &str| two_points(node.get(key)?.get("pts")?);
        let ((start, _), (end, _)) = (ends("feature1")?, ends("feature2")?);
        let mut height = length_in(node, "height").unwrap_or(0);
        if let Some((to, from)) = ends("crossbar") {
            let (up, bar) = (from - start, to - from);
            let distance = from.distance(start).round() as Nm;
            let cross = up.x as f64 * bar.y as f64 - up.y as f64 * bar.x as f64;
            height = if cross > 0.0 { -distance } else { distance };
        }
        Some(Self {
            kind: b"aligned",
            start,
            end,
            height,
            line_width: length_in(node, "width").unwrap_or(MM / 5),
        })
    }

    /// What the lines keep out of, for its text.
    fn text_frame(&self, node: Node, text: &Text) -> TextFrame {
        let pen = ecad_text::pen(&text.style);
        let more = match self.kind {
            b"aligned" => -pen,
            b"leader" => 2 * pen,
            _ => pen,
        };
        let around = TextFrame::around(text, more);
        if self.border_kind(node) == 2 {
            around.rounded(pen)
        } else {
            around
        }
    }

    /// 1 for a box round its text and 2 for a circle. Only a leader has one.
    fn border_kind(&self, node: Node) -> i64 {
        let kind = || node.get("style")?.get("text_frame")?.arg(0)?.integer();
        if self.kind == b"leader" { kind().unwrap_or(0) } else { 0 }
    }

    fn border(&self, node: Node, around: &TextFrame) -> Option<ShapeKind> {
        match (self.border_kind(node), &around.outline) {
            (2, Outline::Circle { radius }) => Some(ShapeKind::Circle {
                centre: around.centre,
                radius: radius.round() as Nm,
            }),
            (1, _) => Some(ShapeKind::Polygon(vec![around.corners()])),
            _ => None,
        }
    }

    /// `None` for a kind this app does not know.
    fn lines(&self, node: Node, text: Option<&Text>, around: Option<&TextFrame>) -> Option<Vec<Line>> {
        let looks = Looks::read(node.get("style"));
        let Self { start, end, .. } = *self;
        let outside = |line| around.map_or_else(|| vec![line], |around| around.outside(line));
        Some(match self.kind {
            b"aligned" | b"orthogonal" => self.crossbar_lines(node, &looks, outside),
            b"center" => cross(start, end - start).to_vec(),
            b"radial" => {
                let mut lines = cross(start, Point::new(0, looks.arrow)).to_vec();
                let leader = length_in(node, "leader_length").unwrap_or(0);
                let radial = resized(end - start, leader as f64);
                lines.extend(outside((end, end + radial)));
                lines.extend(text.into_iter().flat_map(|text| outside((end + radial, text.at))));
                lines.extend(looks.arrow_head(end, radial));
                lines
            }
            b"leader" => {
                let tip = start + resized(end - start, looks.gap as f64);
                let reached = |line: Line| around.map_or(Some(line.1), |around| around.reached(line));
                let bend = reached((start, end)).unwrap_or(end);
                let mut lines = vec![(tip, bend)];
                lines.extend(looks.arrow_head(tip, end - start));
                let to_text = text.and_then(|text| reached((end, text.at)));
                lines.extend(to_text.filter(|_| bend == end).map(|to| (end, to)));
                lines
            }
            _ => return None,
        })
    }

    /// Lines from the measured points to just past the crossbar, the crossbar, and its arrows.
    fn crossbar_lines(&self, node: Node, looks: &Looks, outside: impl Fn(Line) -> Vec<Line>) -> Vec<Line> {
        let (square, bar) = self.crossbar(node);
        let extension = |from: Point, to: Point| {
            let way = to - from;
            let length = Point::ZERO.distance(way);
            let way = if length == 0.0 { square } else { way };
            (
                from + resized(way, looks.gap as f64),
                from + resized(way, length + looks.past as f64),
            )
        };
        let mut lines = vec![extension(self.start, bar.0), extension(self.end, bar.1)];
        lines.extend(outside(bar));
        let along = bar.1 - bar.0;
        let along = if looks.inward { -along } else { along };
        for (tip, along) in [(bar.0, along), (bar.1, -along)] {
            if looks.inward {
                lines.push((tip, tip + resized(along, 2.0 * looks.arrow as f64)));
            }
            lines.extend(looks.arrow_head(tip, along));
        }
        lines
    }

    /// Which way lines go from a point that is on the crossbar already, and the crossbar itself. One that is level or
    /// upright has no lines there.
    fn crossbar(&self, node: Node) -> (Point, Line) {
        let Self { start, end, height, .. } = *self;
        if self.kind == b"aligned" {
            let along = end - start;
            let square = if height > 0 {
                Point::new(-along.y, along.x)
            } else {
                Point::new(along.y, -along.x)
            };
            let away = resized(square, height.abs() as f64);
            return (square, (start + away, end + away));
        }
        let upright = node.get("orientation").and_then(|o| o.arg(0)?.integer()) == Some(1);
        let bar = if upright {
            let x = start.x + height;
            (Point::new(x, start.y), Point::new(x, end.y))
        } else {
            let y = start.y + height;
            (Point::new(start.x, y), Point::new(end.x, y))
        };
        (Point::ZERO, bar)
    }
}

impl Looks {
    fn read(style: Option<Node>) -> Self {
        let length = |key: &str| style.and_then(|style| length_in(style, key));
        let arrow = length("arrow_length").unwrap_or(1_270_000);
        let direction = style.and_then(|style| style.get("arrow_direction"));
        Self {
            arrow,
            gap: length("extension_offset").unwrap_or(0),
            past: length("extension_height").unwrap_or((arrow as f64 * ARROW_ANGLE.to_radians().sin()) as Nm),
            inward: direction.is_some_and(|direction| direction.has("inward")),
        }
    }

    /// The head points at `tip`. `along` is the way its strokes run from there.
    fn arrow_head(&self, tip: Point, along: Point) -> [Line; 2] {
        let stroke = resized(along, self.arrow as f64);
        [ARROW_ANGLE, -ARROW_ANGLE].map(|angle| (tip, tip + stroke.rotated(angle)))
    }
}

fn length_in(node: Node, key: &str) -> Option<Nm> {
    node.get(key).and_then(first_length)
}

fn two_points(pts: Node) -> Option<(Point, Point)> {
    Some((point(pts.arg(0)?)?, point(pts.arg(1)?)?))
}

fn cross(centre: Point, arm: Point) -> [Line; 2] {
    [arm, arm.rotated(90.0)].map(|arm| (centre - arm, centre + arm))
}

/// `v` in its own direction, but `length` long.
fn resized(v: Point, length: f64) -> Point {
    let now = Point::ZERO.distance(v);
    if now == 0.0 {
        return Point::ZERO;
    }
    let by = length / now;
    Point::new((v.x as f64 * by).round() as Nm, (v.y as f64 * by).round() as Nm)
}
