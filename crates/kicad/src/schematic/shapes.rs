//! Drawn lines, arcs, circles, boxes, outlines and curves.

use ecad_model::{Arc3, Fill, LineStyle, Nm, Point, SchFill, SchShape, ShapeKind};

use super::reader::{DrawnIn, Reader};
use crate::Node;
use crate::values::{colour, first_length, first_raw, point, points, stroke};

impl<'a> Reader<'a> {
    pub fn shape(&mut self, node: Node<'a>, drawn_in: DrawnIn, shapes: &mut Vec<SchShape>) {
        let (mut line, mut filled, mut radius) = (None, SchFill::None, 0);
        for word in node.args() {
            match word.word() {
                b"stroke" => line = Some(stroke(word, &mut self.notes)),
                b"fill" => filled = fill(word),
                b"radius" => radius = first_length(word).unwrap_or(0),
                b"pts" | b"start" | b"mid" | b"end" | b"center" | b"private" => {}
                _ => self.notes.unknown(word),
            }
        }
        let Some(kinds) = self.shape_kinds(node, drawn_in, radius, filled != SchFill::None) else {
            self.notes.problem("a drawing without its points", node);
            return;
        };
        // KiCad 6 drew the lines of a sheet dashed unless told otherwise.
        let was_dashed = node.head() == b"polyline" && drawn_in == DrawnIn::Sheet && self.version <= 20211123;
        let usual = if was_dashed && line.is_some() {
            LineStyle::Dash
        } else {
            LineStyle::Solid
        };
        for kind in kinds {
            shapes.push(SchShape {
                kind,
                width: line.as_ref().map_or(0, |l| l.width),
                style: line.as_ref().and_then(|l| l.style).unwrap_or(usual),
                fill: filled,
                colour: line.as_ref().and_then(|l| l.colour),
                src: Some(node.id()),
            });
        }
    }

    /// A row of lines becomes one shape for each of them, unless it is closed or filled.
    fn shape_kinds(
        &mut self,
        node: Node<'a>,
        drawn_in: DrawnIn,
        radius: Nm,
        is_filled: bool,
    ) -> Option<Vec<ShapeKind>> {
        let place = |key: &str| node.get(key).and_then(point).map(|p| drawn_in.place(p));
        let corners: Vec<Point> = match node.get("pts") {
            Some(pts) => points(pts, &mut self.notes)
                .into_iter()
                .map(|p| drawn_in.place(p))
                .collect(),
            None => Vec::new(),
        };
        let only = match node.head() {
            b"arc" => self.arc(node, drawn_in)?,
            b"circle" => ShapeKind::Circle {
                centre: place("center")?,
                radius,
            },
            b"rectangle" => ShapeKind::Rect {
                a: place("start")?,
                b: place("end")?,
                radius,
            },
            b"bezier" => ShapeKind::Bezier(corners.try_into().ok()?),
            _ if corners.len() < 2 => return None,
            _ if is_filled || (corners.len() > 3 && corners.first() == corners.last()) => {
                ShapeKind::Polygon(vec![corners])
            }
            _ => {
                let lines = corners.windows(2);
                return Some(lines.map(|w| ShapeKind::Line { start: w[0], end: w[1] }).collect());
            }
        };
        Some(vec![only])
    }

    fn arc(&self, node: Node<'a>, drawn_in: DrawnIn) -> Option<ShapeKind> {
        let place = |of: Node, key: &str| of.get(key).and_then(point).map(|p| drawn_in.place(p));
        let (start, end) = (place(node, "start")?, place(node, "end")?);
        // Old arcs give their centre instead of a point half way.
        let mid = place(node, "mid").or_else(|| {
            let centre = place(node.get("radius")?, "at")?;
            Some(half_way(centre, start, end))
        })?;
        let mut arc = Arc3 { start, mid, end };
        let Some(sweep) = arc.sweep() else {
            return Some(ShapeKind::Line { start, end });
        };
        // Symbols before KiCad 7 only have arcs up to half a circle, though some files say otherwise.
        let is_too_long = sweep.by.abs() > std::f64::consts::PI * 1.001;
        if drawn_in == DrawnIn::Symbol && self.version <= 20230121 && is_too_long {
            let centre = Point::new(sweep.cx.round() as Nm, sweep.cy.round() as Nm);
            arc.mid = half_way(centre, start, end);
        }
        Some(ShapeKind::Arc(arc))
    }

    /// An area with rules of its own, which is drawn as a closed outline. Its place in `shapes` goes
    /// to `areas`.
    pub fn rule_area(&mut self, node: Node<'a>, shapes: &mut Vec<SchShape>, areas: &mut Vec<u32>) {
        for word in node.args() {
            match word.head() {
                b"polyline" => {
                    let from = shapes.len();
                    self.shape(word, DrawnIn::Sheet, shapes);
                    close(shapes, from);
                    shapes[from..].iter_mut().for_each(|s| s.src = Some(node.id()));
                    areas.push(from as u32);
                }
                _ => self.flag(word),
            }
        }
    }
}

pub(super) fn fill(node: Node) -> SchFill {
    let own = node.get("color").and_then(colour);
    match node.get("type").map_or(&b""[..], first_raw) {
        b"outline" => SchFill::Outline,
        b"background" => SchFill::Background,
        b"color" => own.map_or(SchFill::None, SchFill::Colour),
        b"hatch" => SchFill::Pattern(Fill::Hatch),
        b"reverse_hatch" => SchFill::Pattern(Fill::ReverseHatch),
        b"cross_hatch" => SchFill::Pattern(Fill::CrossHatch),
        _ => SchFill::None,
    }
}

/// The point half way along an arc from `a` to `b`, by the way round that is shorter.
fn half_way(centre: Point, a: Point, b: Point) -> Point {
    // Square to the chord, as the centre of an old arc is not quite as far from one end as from the other.
    let (chord, to_start) = (b - a, a - centre);
    let radius = (to_start.x as f64).hypot(to_start.y as f64);
    let chord_length = (chord.x as f64).hypot(chord.y as f64).max(1.0);
    let square = Point::new(-chord.y, chord.x);
    let half = a - centre + (b - centre);
    let same_way = half.x as f64 * square.x as f64 + half.y as f64 * square.y as f64;
    // Half a circle has no shorter way: old files draw it against the clock from the end.
    let side = if same_way.abs() > radius * chord_length * 1e-3 {
        same_way.signum()
    } else {
        1.0
    };
    let by = side * radius / chord_length;
    centre
        + Point::new(
            (square.x as f64 * by).round() as Nm,
            (square.y as f64 * by).round() as Nm,
        )
}

/// Makes the lines from `from` on into one closed outline.
fn close(shapes: &mut Vec<SchShape>, from: usize) {
    let corners: Vec<Point> = shapes[from..]
        .iter()
        .filter_map(|s| match s.kind {
            ShapeKind::Line { start, .. } => Some(start),
            _ => None,
        })
        .collect();
    let last = shapes.last().map(|s| s.kind.clone());
    if let (Some(first), Some(ShapeKind::Line { end, .. })) = (shapes.get_mut(from), last) {
        first.kind = ShapeKind::Polygon(vec![corners.into_iter().chain([end]).collect()]);
        shapes.truncate(from + 1);
    }
}
