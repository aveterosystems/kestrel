//! Text boxes, and the cells of tables, which are made the same way.
//!
//! Where the text goes is ported from KiCad's `pcbnew/pcb_textbox.cpp` and `common/eda_shape.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{
    Fill, HAlign, LayerId, MM, NetId, Nm, Point, Polygon, Rect, Shape, ShapeKind, Text, TextStyle, VAlign,
};

use super::items::Items;
use super::reader::{Frame, Reader};
use super::texts::DEFAULT_TEXT_SIZE;
use crate::Node;
use crate::notes::Notes;
use crate::values::{Stroke, effects, first_number, point, points, stroke};

/// A text box or a cell of a table.
pub(super) struct TextBox {
    /// As its text sees them: top left, then clockwise.
    pub corners: [Point; 4],
    outline: Vec<Point>,
    pub text: Option<Text>,
    border: Option<Stroke>,
    layer: Option<LayerId>,
    /// Columns and rows it covers. Zero when another cell covers it.
    pub span: (i64, i64),
}

/// What the words of a text box say, before they are put together.
#[derive(Default)]
struct Written {
    start: Option<Point>,
    end: Option<Point>,
    /// Given instead of two corners when the box is turned.
    outline: Vec<Point>,
    angle: f64,
    border: Option<Stroke>,
    bordered: Option<bool>,
    /// Left, top, right and bottom.
    margins: Option<[Nm; 4]>,
    layer: Option<LayerId>,
    knockout: bool,
    span: (i64, i64),
    style: Option<TextStyle>,
    outlines: Option<Arc<Vec<Polygon>>>,
}

impl<'a> Reader<'a> {
    pub fn text_box(&self, node: Node<'a>, frame: &Frame, items: &mut Items<'a>) {
        let Some(text_box) = self.read_text_box(node, frame, &mut items.notes) else {
            return;
        };
        if let (Some(border), Some(layer)) = (text_box.border, text_box.layer) {
            items.shapes.push(Shape {
                kind: ShapeKind::Polygon(vec![text_box.outline]),
                width: if border.width > 0 { border.width } else { MM / 10 },
                style: border.style.unwrap_or_default(),
                fill: Fill::None,
                layer,
                net: NetId::NONE,
                src: Some(node.id()),
            });
        }
        items.texts.extend(text_box.text);
    }

    pub fn read_text_box(&self, node: Node<'a>, frame: &Frame, notes: &mut Notes<'a>) -> Option<TextBox> {
        let written = self.read_words(node, frame, notes);
        let outline = match (written.start, written.end) {
            _ if !written.outline.is_empty() => written.outline,
            (Some(a), Some(b)) => vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)],
            _ => {
                notes.problem("a text box without corners", node);
                return None;
            }
        };
        let style = written
            .style
            .unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, notes).style);
        let pen = written.border.as_ref().map_or(0, |b| b.width.max(0));
        let border = written.border.filter(|b| written.bordered.unwrap_or(b.width >= 0));
        let usual_margin = pen / 2 + (style.size.1 as f64 * 0.75).round() as Nm;
        // Inside a footprint the box is turned with it, so its corners are found before that turn.
        let corners = corners(&outline, written.angle, pen);
        let margins = written.margins.unwrap_or([usual_margin; 4]);
        let at = anchor(corners, &style, written.angle, margins);
        let frame_angle = if frame.in_footprint { frame.place.angle } else { 0.0 };
        let words = node.args().find(|v| !v.is_list() && v.raw() != b"locked");
        let words = words.map(|w| self.words(w)).filter(|w| !w.is_empty());
        let text = words.zip(written.layer).map(|(text, layer)| Text {
            text,
            at,
            angle: (written.angle + frame_angle).rem_euclid(360.0),
            room: Some(room(corners, &style, written.angle, margins, node)),
            style,
            layer,
            knockout: written.knockout,
            outlines: written.outlines,
            visible: true,
            src: Some(node.id()),
        });
        Some(TextBox {
            corners,
            outline,
            text,
            border,
            layer: written.layer,
            span: written.span,
        })
    }

    fn read_words(&self, node: Node<'a>, frame: &Frame, notes: &mut Notes<'a>) -> Written {
        let mut written = Written {
            span: (1, 1),
            ..Default::default()
        };
        for word in node.args().filter(|word| word.is_list()) {
            match word.head() {
                b"start" => written.start = point(word),
                b"end" => written.end = point(word),
                b"pts" => written.outline = points(word, notes),
                b"angle" => written.angle = first_number(word).unwrap_or(0.0),
                b"stroke" => written.border = Some(stroke(word, notes)),
                b"border" => written.bordered = Some(word.is_on()),
                b"margins" => {
                    let mut given = word.args().map(|m| m.length().unwrap_or(0));
                    written.margins = Some([0; 4].map(|_| given.next().unwrap_or(0)));
                }
                b"layer" => written.layer = self.layers.of_item(Some(word), node, notes),
                b"knockout" => written.knockout = word.is_on(),
                b"span" => {
                    let count = |n| word.arg(n).and_then(Node::integer).unwrap_or(1);
                    written.span = (count(0), count(1));
                }
                b"effects" => written.style = Some(effects(Some(word), DEFAULT_TEXT_SIZE, notes).style),
                b"render_cache" => written.outlines = Some(self.outlines(word, frame, notes)),
                _ => notes.unknown(word),
            }
        }
        written
    }
}

/// The corners of a box or outline as its text sees them: top left, then clockwise. KiCad counts the line round an
/// upright one as part of it.
fn corners(points: &[Point], angle: f64, pen: Nm) -> [Point; 4] {
    let angle = angle.rem_euclid(360.0);
    let quarter = (angle / 90.0).round();
    if angle == quarter * 90.0 {
        let r = Rect::around(points.iter().copied()).grown(pen / 2);
        let (tl, tr) = (r.min, Point::new(r.max.x, r.min.y));
        let (br, bl) = (r.max, Point::new(r.min.x, r.max.y));
        return match quarter as i64 % 4 {
            0 => [tl, tr, br, bl],
            1 => [bl, tl, tr, br],
            2 => [br, bl, tl, tr],
            _ => [tr, br, bl, tl],
        };
    }
    let least = |key: fn(&Point) -> Nm| points.iter().copied().min_by_key(key).unwrap_or_default();
    let (left, right) = (least(|p| p.x), least(|p| -p.x));
    let (top, bottom) = (least(|p| p.y), least(|p| -p.y));
    match angle {
        a if a < 90.0 => [left, top, right, bottom],
        a if a < 180.0 => [bottom, left, top, right],
        a if a < 270.0 => [right, bottom, left, top],
        _ => [top, right, bottom, left],
    }
}

/// How wide the lines of its text can be.
fn room(corners: [Point; 4], style: &TextStyle, angle: f64, margins: [Nm; 4], node: Node) -> Nm {
    let [left, top, right, bottom] = margins;
    let margins = if angle.rem_euclid(180.0) == 0.0 {
        left + right
    } else {
        top + bottom
    };
    let pen = match node.head() {
        b"table_cell" => ecad_text::pen(style),
        _ => style.thickness.unwrap_or(0),
    };
    corners[0].distance(corners[1]) as Nm - margins - pen
}

fn middle(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)
}

/// Where the text of a box is anchored, by its alignment and the margins left, top, right, bottom.
fn anchor(corners: [Point; 4], style: &TextStyle, angle: f64, margins: [Nm; 4]) -> Point {
    let h = match (style.mirrored, style.h) {
        (true, HAlign::Left) => HAlign::Right,
        (true, HAlign::Right) => HAlign::Left,
        (_, h) => h,
    };
    let across = |a: Point, b: Point| match h {
        HAlign::Left => a,
        HAlign::Centre => middle(a, b),
        HAlign::Right => b,
    };
    let (top, bottom) = (across(corners[0], corners[1]), across(corners[3], corners[2]));
    let at = match style.v {
        VAlign::Top => top,
        VAlign::Middle => middle(top, bottom),
        VAlign::Bottom => bottom,
    };
    let offset = Point::new(
        match h {
            HAlign::Left => margins[0],
            HAlign::Centre => 0,
            HAlign::Right => -margins[2],
        },
        match style.v {
            VAlign::Top => margins[1],
            VAlign::Middle => 0,
            VAlign::Bottom => -margins[3],
        },
    );
    at + offset.rotated(angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_start_where_the_text_does() {
        let p = Point::new;
        let square = [p(0, 0), p(10, 0), p(10, 4), p(0, 4)];
        assert_eq!(corners(&square, 0.0, 0), square);
        assert_eq!(corners(&square, 0.0, 2)[0], p(-1, -1));
        assert_eq!(corners(&square, 90.0, 0), [p(0, 4), p(0, 0), p(10, 0), p(10, 4)]);
        // Any other angle has to agree with a box that was turned by it.
        let long = [p(0, 0), p(1000, 0), p(1000, 100), p(0, 100)];
        for angle in [30.0, 120.0, 210.0, 300.0] {
            let turned = long.map(|c| c.rotated(angle));
            assert_eq!(corners(&turned, angle, 2), turned, "{angle}");
        }
    }
}
