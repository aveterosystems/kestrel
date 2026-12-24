//! Dimensions, as the lines, arrows and texts KiCad draws for them.
//!
//! Ported from KiCad's `pcbnew/pcb_dimension.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{MM, Nm, Point, Text};

use super::items::Items;
use super::reader::{Frame, Reader};
use super::shapes::line;
use crate::Node;
use crate::values::{first_length, first_raw, point};

/// Half the angle between the two strokes of an arrow head.
const ARROW_ANGLE: f64 = 27.5;

type Line = (Point, Point);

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
        let Some(lines) = measured.lines(node) else {
            items.notes.unknown(node);
            return;
        };
        items
            .notes
            .approximate("a dimension, whose lines do not stop at its text", node);
        for (start, end) in lines {
            let (start, end) = (frame.local(start), frame.local(end));
            items.shapes.push(line(start, end, measured.line_width, layer, node));
        }
        if let Some(text) = node.get("gr_text")
            && measured.kind != b"center"
        {
            let value = text.arg(0).map(|v| self.words(v)).unwrap_or_default();
            // The text is placed on the board even when the dimension is in a footprint.
            let on_board = Frame {
                in_footprint: false,
                ..*frame
            };
            let text = self.text(text, value, &on_board, &mut items.notes);
            items.texts.extend(text.map(|text| Text {
                at: frame.local(text.at),
                src: Some(node.id()),
                ..text
            }));
        }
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

    /// `None` for a kind this app does not know.
    fn lines(&self, node: Node) -> Option<Vec<Line>> {
        let looks = Looks::read(node.get("style"));
        let Self { start, end, .. } = *self;
        Some(match self.kind {
            b"aligned" | b"orthogonal" => self.crossbar_lines(node, &looks),
            b"center" => cross(start, end - start).to_vec(),
            b"radial" => {
                let mut lines = cross(start, Point::new(0, looks.arrow)).to_vec();
                let leader = length_in(node, "leader_length").unwrap_or(0);
                let radial = resized(end - start, leader as f64);
                lines.push((end, end + radial));
                lines.extend(looks.arrow_head(end, radial));
                lines
            }
            b"leader" => {
                let tip = start + resized(end - start, looks.gap as f64);
                let mut lines = vec![(tip, end)];
                lines.extend(looks.arrow_head(tip, end - start));
                lines
            }
            _ => return None,
        })
    }

    /// Lines from the measured points to just past the crossbar, the crossbar, and its arrows.
    fn crossbar_lines(&self, node: Node, looks: &Looks) -> Vec<Line> {
        let (away, bar) = self.crossbar(node);
        let extension = |from: Point, to: Point| {
            let way = to - from;
            let length = Point::ZERO.distance(way);
            let way = if length == 0.0 { away } else { way };
            (
                from + resized(way, looks.gap as f64),
                from + resized(way, length + looks.past as f64),
            )
        };
        let mut lines = vec![extension(self.start, bar.0), extension(self.end, bar.1), bar];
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

    /// The way from what is measured to the crossbar, and the crossbar itself.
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
            return (away, (start + away, end + away));
        }
        let upright = node.get("orientation").and_then(|o| o.arg(0)?.integer()) == Some(1);
        if upright {
            let away = Point::new(height, 0);
            (away, (start + away, Point::new(start.x + height, end.y)))
        } else {
            let away = Point::new(0, height);
            (away, (start + away, Point::new(end.x, start.y + height)))
        }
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
