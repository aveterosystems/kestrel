//! Board items the model has no type for, as the lines and texts KiCad draws for them:
//! dimensions, text boxes, tables and targets.
//!
//! The shapes are ported from KiCad's `pcbnew/pcb_dimension.cpp`, `pcbnew/pcb_textbox.cpp`,
//! `pcbnew/pcb_table.cpp`, `common/eda_shape.cpp` and `pcbnew/plot_brditems_plotter.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use crate::Node;
use crate::board::{DEFAULT_TEXT, Frame, Out, Reader};
use crate::common::*;
use crate::notes::Notes;

/// Half the angle between the two strokes of an arrow head.
const ARROW_ANGLE: f64 = 27.5;

/// `v` in its own direction, but `length` long.
fn resized(v: Point, length: f64) -> Point {
    let now = Point::ZERO.distance(v);
    if now == 0.0 {
        return Point::ZERO;
    }
    let by = length / now;
    Point::new((v.x as f64 * by).round() as Nm, (v.y as f64 * by).round() as Nm)
}

/// The corners of a box or outline as its text sees them: top left, then clockwise.
fn corners(points: &[Point], angle: f64) -> [Point; 4] {
    let angle = angle.rem_euclid(360.0);
    let quarter = (angle / 90.0).round();
    if angle == quarter * 90.0 {
        let r = Rect::around(points.iter().copied());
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

fn middle(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)
}

/// Where the text of a box is anchored, by its alignment and the margins left, top, right, bottom.
fn anchor(c: [Point; 4], style: &TextStyle, angle: f64, margins: [Nm; 4]) -> Point {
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
    let (top, bottom) = (across(c[0], c[1]), across(c[3], c[2]));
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

/// A text box or a cell of a table.
struct Cell {
    corners: [Point; 4],
    outline: Vec<Point>,
    text: Option<Text>,
    border: Option<Stroke>,
    layer: Option<LayerId>,
    /// Columns and rows it covers. Zero when another cell covers it.
    span: (i64, i64),
}

impl<'a> Reader<'a> {
    fn line(&self, start: Point, end: Point, width: Nm, style: LineStyle, layer: LayerId, src: Node) -> Shape {
        Shape {
            kind: ShapeKind::Line { start, end },
            width,
            style,
            fill: Fill::None,
            layer,
            net: NetId::NONE,
            src: Some(src.id()),
        }
    }

    fn cell(&self, node: Node<'a>, frame: &Frame, notes: &mut Notes<'a>) -> Option<Cell> {
        let (mut start, mut end, mut outline, mut angle) = (None, None, Vec::new(), 0.0);
        let (mut border, mut bordered, mut margins) = (None, None, None);
        let (mut layer, mut knockout, mut span) = (None, false, (1, 1));
        let (mut style, mut outlines) = (None, None);
        let words = node.args().find(|v| !v.is_list() && v.raw() != b"locked");
        for c in node.args().filter(|c| c.is_list()) {
            match c.head() {
                b"start" => start = point(c),
                b"end" => end = point(c),
                b"pts" => outline = points(c, notes),
                b"angle" => angle = first_number(c).unwrap_or(0.0),
                b"stroke" => border = Some(stroke(c, notes)),
                b"border" => bordered = Some(c.is_on()),
                b"margins" => {
                    let mut m = c.args().map(|m| m.length().unwrap_or(0));
                    margins = Some([0; 4].map(|_| m.next().unwrap_or(0)));
                }
                b"layer" => layer = self.layer(Some(c), node, notes),
                b"knockout" => knockout = c.is_on(),
                b"span" => {
                    let n = |i| c.arg(i).and_then(Node::integer).unwrap_or(1);
                    span = (n(0), n(1));
                }
                b"effects" => style = Some(effects(Some(c), DEFAULT_TEXT, notes).style),
                b"render_cache" => outlines = Some(self.outlines(c, frame, notes)),
                _ => notes.unknown(c),
            }
        }
        if outline.is_empty() {
            let (Some(a), Some(b)) = (start, end) else {
                notes.problem("a text box without corners", node);
                return None;
            };
            outline = vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
        }
        let style = style.unwrap_or_else(|| effects(None, DEFAULT_TEXT, notes).style);
        let border = border.filter(|b| bordered.unwrap_or(b.width >= 0));
        let usual = border.as_ref().map_or(0, |b| b.width / 2) + (style.size.1 as f64 * 0.75).round() as Nm;
        // Inside a footprint the box is turned with it, so its corners are found before that turn.
        let corners = corners(&outline, angle);
        let at = anchor(corners, &style, angle, margins.unwrap_or([usual; 4]));
        let text = words
            .map(|w| self.words(w))
            .filter(|w| !w.is_empty())
            .zip(layer)
            .map(|(text, layer)| Text {
                text,
                at,
                angle: (angle + if frame.in_footprint { frame.place.angle } else { 0.0 }).rem_euclid(360.0),
                style,
                layer,
                knockout,
                outlines,
                visible: true,
                src: Some(node.id()),
            });
        Some(Cell {
            corners,
            outline,
            text,
            border,
            layer,
            span,
        })
    }

    pub fn text_box(&self, node: Node<'a>, frame: &Frame, out: &mut Out<'a>) {
        let Some(cell) = self.cell(node, frame, &mut out.notes) else {
            return;
        };
        // The model has no width to break the lines at.
        out.notes
            .approximate("a text box, whose lines are not broken to its width", node);
        if let (Some(border), Some(layer)) = (cell.border, cell.layer) {
            out.shapes.push(Shape {
                kind: ShapeKind::Polygon(vec![cell.outline]),
                width: if border.width > 0 { border.width } else { MM / 10 },
                style: border.style.unwrap_or_default(),
                fill: Fill::None,
                layer,
                net: NetId::NONE,
                src: Some(node.id()),
            });
        }
        out.texts.extend(cell.text);
    }

    pub fn table(&self, node: Node<'a>, frame: &Frame, out: &mut Out<'a>) {
        let Some(layer) = self.layer(node.get("layer"), node, &mut out.notes) else {
            return;
        };
        let mut cells = Vec::new();
        for c in node.get("cells").into_iter().flat_map(Node::args) {
            match self.cell(c, frame, &mut out.notes) {
                Some(cell) => cells.push(cell),
                None => return,
            }
        }
        out.notes
            .approximate("a table, whose text is not broken to its cells", node);
        let boxes: Vec<_> = cells.iter().map(|c| (c.corners, c.span)).collect();
        for (a, b, s) in table_rules(node, &boxes, &mut out.notes) {
            let width = if s.width > 0 { s.width } else { MM / 10 };
            out.shapes
                .push(self.line(a, b, width, s.style.unwrap_or_default(), layer, node));
        }
        // Whatever changes a table changes all of it, so its texts go by its number and not their own.
        let src = Some(node.id());
        out.texts
            .extend(cells.into_iter().filter_map(|c| c.text).map(|t| Text { src, ..t }));
    }

    pub fn target(&self, node: Node<'a>, out: &mut Out<'a>) {
        let (Some(at), Some(size)) = (node.get("at").and_then(point), node.get("size").and_then(first_length)) else {
            out.notes.problem("a target without a place and size", node);
            return;
        };
        let Some(layer) = self.layer(node.get("layer"), node, &mut out.notes) else {
            return;
        };
        let width = node
            .get("width")
            .and_then(first_length)
            .filter(|&w| w > 0)
            .unwrap_or(MM / 10);
        let arm = size / 2;
        let (radius, ends) = if node.has("x") {
            (arm, [Point::new(arm, arm), Point::new(arm, -arm)])
        } else {
            (size / 3, [Point::new(arm, 0), Point::new(0, arm)])
        };
        for end in ends {
            out.shapes
                .push(self.line(at - end, at + end, width, LineStyle::Solid, layer, node));
        }
        out.shapes.push(Shape {
            kind: ShapeKind::Circle { centre: at, radius },
            ..self.line(at, at, width, LineStyle::Solid, layer, node)
        });
    }

    pub fn dimension(&self, node: Node<'a>, frame: &Frame, out: &mut Out<'a>) {
        let Some(layer) = self.layer(node.get("layer"), node, &mut out.notes) else {
            return;
        };
        let nm = |of: Option<Node>, key: &str| of.and_then(|o| o.get(key)).and_then(first_length);
        let style = node.get("style");
        let ends = |key: &str| {
            let pts = node.get(key)?;
            let pts = if key == "pts" { pts } else { pts.get("pts")? };
            Some((point(pts.arg(0)?)?, point(pts.arg(1)?)?))
        };
        let mut height = nm(Some(node), "height").unwrap_or(0);
        let (kind, width, found) = match node.get("type") {
            Some(t) => {
                let kind = t.arg(0).map_or(&b""[..], Node::raw);
                (kind, nm(style, "thickness").unwrap_or(MM / 5), ends("pts"))
            }
            None => {
                // KiCad 5 stored the lines it drew instead of what was measured.
                let both = ends("feature1").zip(ends("feature2")).map(|((a, _), (b, _))| (a, b));
                if let (Some((start, _)), Some((to, from))) = (both, ends("crossbar")) {
                    let (up, bar) = (from - start, to - from);
                    let long = from.distance(start).round() as Nm;
                    let cross = up.x as f64 * bar.y as f64 - up.y as f64 * bar.x as f64;
                    height = if cross > 0.0 { -long } else { long };
                }
                (&b"aligned"[..], nm(Some(node), "width").unwrap_or(MM / 5), both)
            }
        };
        let Some((start, end)) = found else {
            out.notes.problem("a dimension without its two points", node);
            return;
        };
        let arrow = nm(style, "arrow_length").unwrap_or(1_270_000);
        let gap = nm(style, "extension_offset").unwrap_or(0);
        let past = nm(style, "extension_height").unwrap_or((arrow as f64 * ARROW_ANGLE.to_radians().sin()) as Nm);
        let inward = style
            .and_then(|s| s.get("arrow_direction"))
            .is_some_and(|d| d.has("inward"));

        let mut lines: Vec<(Point, Point)> = Vec::new();
        // The head points at `tip`. `along` is the way its strokes run from there.
        let head = |lines: &mut Vec<(Point, Point)>, tip: Point, along: Point, tail: bool| {
            let stroke = resized(along, arrow as f64);
            if tail {
                lines.push((tip, tip + resized(along, 2.0 * arrow as f64)));
            }
            lines.push((tip, tip + stroke.rotated(ARROW_ANGLE)));
            lines.push((tip, tip + stroke.rotated(-ARROW_ANGLE)));
        };
        match kind {
            b"aligned" | b"orthogonal" => {
                let upright = node.get("orientation").and_then(|o| o.arg(0)?.integer()) == Some(1);
                let (out_from, bar) = if kind == b"aligned" {
                    let d = end - start;
                    let away = if height > 0 {
                        Point::new(-d.y, d.x)
                    } else {
                        Point::new(d.y, -d.x)
                    };
                    let away = resized(away, height.abs() as f64);
                    (away, (start + away, end + away))
                } else if upright {
                    (
                        Point::new(height, 0),
                        (start + Point::new(height, 0), Point::new(start.x + height, end.y)),
                    )
                } else {
                    (
                        Point::new(0, height),
                        (start + Point::new(0, height), Point::new(end.x, start.y + height)),
                    )
                };
                // Lines from the measured points to just past the crossbar.
                let mut extension = |from: Point, to: Point| {
                    let v = to - from;
                    let long = Point::ZERO.distance(v);
                    let v = if long == 0.0 { out_from } else { v };
                    lines.push((from + resized(v, gap as f64), from + resized(v, long + past as f64)));
                };
                extension(start, bar.0);
                extension(end, bar.1);
                lines.push(bar);
                let along = bar.1 - bar.0;
                let along = if inward { -along } else { along };
                head(&mut lines, bar.0, along, inward);
                head(&mut lines, bar.1, -along, inward);
            }
            b"center" | b"radial" => {
                let arm = if kind == b"center" {
                    end - start
                } else {
                    Point::new(0, arrow)
                };
                for arm in [arm, arm.rotated(90.0)] {
                    lines.push((start - arm, start + arm));
                }
                if kind == b"radial" {
                    let leader = nm(Some(node), "leader_length").unwrap_or(0);
                    let radial = resized(end - start, leader as f64);
                    lines.push((end, end + radial));
                    head(&mut lines, end, radial, false);
                }
            }
            b"leader" => {
                let tip = start + resized(end - start, gap as f64);
                lines.push((tip, end));
                head(&mut lines, tip, end - start, false);
            }
            _ => {
                out.notes.unknown(node);
                return;
            }
        }
        out.notes
            .approximate("a dimension, whose lines do not stop at its text", node);
        for (a, b) in lines {
            let (a, b) = (frame.local(a), frame.local(b));
            out.shapes.push(self.line(a, b, width, LineStyle::Solid, layer, node));
        }
        if let Some(t) = node.get("gr_text")
            && kind != b"center"
        {
            let value = t.arg(0).map(|v| self.words(v)).unwrap_or_default();
            // The text is placed on the board even when the dimension is in a footprint.
            let on_board = Frame {
                in_footprint: false,
                ..*frame
            };
            let text = self.text(t, value, &on_board, &mut out.notes);
            out.texts.extend(text.map(|t| Text {
                at: frame.local(t.at),
                src: Some(node.id()),
                ..t
            }));
        }
    }
}

/// The lines a table draws between and round its cells, which are given with their corners and span.
pub(crate) fn table_rules<'a>(
    node: Node<'a>,
    cells: &[([Point; 4], (i64, i64))],
    notes: &mut Notes<'a>,
) -> Vec<(Point, Point, Stroke)> {
    let columns = node.get("column_count").and_then(|c| c.arg(0)?.integer()).unwrap_or(0);
    let columns = usize::try_from(columns).unwrap_or(0);
    if columns == 0 || cells.is_empty() || !cells.len().is_multiple_of(columns) {
        notes.problem("a table whose cells do not fill its columns", node);
        return Vec::new();
    }
    let rows = cells.len() / columns;
    let mut rule = |part: Option<Node<'a>>| {
        let own = part.and_then(|p| p.get("stroke")).map(|s| stroke(s, notes));
        let on = |name| part.and_then(|p| p.get(name)).is_some_and(Node::is_on);
        let none = Stroke {
            width: 0,
            style: None,
            colour: None,
        };
        (
            own.unwrap_or(none),
            on("external") || on("rows"),
            on("header") || on("cols"),
        )
    };
    let (border, external, header) = rule(node.get("border"));
    let (inner, by_row, by_column) = rule(node.get("separators"));
    let mut lines = Vec::new();
    for (n, (c, span)) in cells.iter().enumerate() {
        let (row, column) = (n / columns, n % columns);
        let head = row == 0 && header;
        let style = if head { border } else { inner };
        let ends_at = |from: usize, span: i64, all: usize| span != 0 && from as i64 + span != all as i64;
        if column + 1 < columns && (head || by_column) && ends_at(column, span.0, columns) {
            lines.push((c[1], c[2], style));
        }
        if row + 1 < rows && (head || by_row) && ends_at(row, span.1, rows) {
            lines.push((c[2], c[3], style));
        }
    }
    if external {
        let corner = |row: usize, column: usize, n: usize| cells[row * columns + column].0[n];
        let c = [
            corner(0, 0, 0),
            corner(0, columns - 1, 1),
            corner(rows - 1, columns - 1, 2),
            corner(rows - 1, 0, 3),
        ];
        lines.extend((0..4).map(|n| (c[n], c[(n + 1) % 4], border)));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_start_where_the_text_does() {
        let p = Point::new;
        let square = [p(0, 0), p(10, 0), p(10, 4), p(0, 4)];
        assert_eq!(corners(&square, 0.0), square);
        assert_eq!(corners(&square, 90.0), [p(0, 4), p(0, 0), p(10, 0), p(10, 4)]);
        // Any other angle has to agree with a box that was turned by it.
        let long = [p(0, 0), p(1000, 0), p(1000, 100), p(0, 100)];
        for angle in [30.0, 120.0, 210.0, 300.0] {
            let turned = long.map(|c| c.rotated(angle));
            assert_eq!(corners(&turned, angle), turned, "{angle}");
        }
    }
}
