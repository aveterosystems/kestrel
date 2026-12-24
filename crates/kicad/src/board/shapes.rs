//! Drawn lines, arcs, circles, boxes, outlines and curves.

use ecad_model::{Arc3, Fill, LayerId, LineStyle, MM, NetId, Nm, Point, Shape, ShapeKind};

use super::reader::Reader;
use crate::Node;
use crate::notes::Notes;
use crate::values::{first_length, first_number, point, points, stroke};

/// What the words of a drawing say, before they are put together.
#[derive(Default)]
struct Written<'a> {
    start: Option<Point>,
    mid: Option<Point>,
    end: Option<Point>,
    centre: Option<Point>,
    angle: Option<f64>,
    radius: Nm,
    /// The list of points of an outline or curve.
    corners: Option<Node<'a>>,
    width: Nm,
    style: LineStyle,
    fill: Option<Fill>,
    layer: Option<LayerId>,
    /// The mask layer it opens as well.
    mask: Option<LayerId>,
    mask_margin: Option<Nm>,
    net: NetId,
}

impl<'a> Reader<'a> {
    /// A drawing, and a second one if it opens the mask as well. `layer` is for those that do not
    /// name one, as in a pad.
    pub fn shapes(&self, node: Node<'a>, layer: Option<LayerId>, notes: &mut Notes<'a>) -> Vec<Shape> {
        let written = self.read_drawing(node, layer, notes);
        let Some(kind) = self.shape_kind(node, &written, notes) else {
            notes.problem("a drawing without all of its points", node);
            return Vec::new();
        };
        let Some(layer) = written.layer else {
            return Vec::new();
        };
        let mut width = written.width;
        let fill = written.fill.unwrap_or_else(|| match kind {
            ShapeKind::Rect { .. } | ShapeKind::Circle { .. } if width == 0 => Fill::Solid,
            ShapeKind::Polygon(_) if !self.layers.is_edge(layer) => Fill::Solid,
            _ => Fill::None,
        });
        if width <= 0 {
            width = if fill == Fill::None { MM / 10 } else { 0 };
        }
        let shape = Shape {
            kind,
            width,
            style: written.style,
            fill,
            layer,
            net: written.net,
            src: Some(node.id()),
        };
        let opening = written.mask.map(|mask| Shape {
            layer: mask,
            net: NetId::NONE,
            width: width + 2 * written.mask_margin.unwrap_or(self.mask_margin).max(-width / 2),
            ..shape.clone()
        });
        std::iter::once(shape).chain(opening).collect()
    }

    fn read_drawing(&self, node: Node<'a>, layer: Option<LayerId>, notes: &mut Notes<'a>) -> Written<'a> {
        let mut written = Written {
            layer,
            ..Default::default()
        };
        for word in node.args() {
            match word.word() {
                b"start" => written.start = point(word),
                b"mid" => written.mid = point(word),
                b"end" => written.end = point(word),
                b"center" => written.centre = point(word),
                b"angle" => written.angle = first_number(word),
                b"radius" => written.radius = first_length(word).unwrap_or(0),
                b"pts" => written.corners = Some(word),
                b"width" => written.width = first_length(word).unwrap_or(0),
                b"stroke" => {
                    let stroke = stroke(word, notes);
                    written.width = stroke.width;
                    written.style = stroke.style.unwrap_or_default();
                }
                b"fill" => written.fill = Some(fill(word)),
                b"layer" => written.layer = self.layers.of_item(Some(word), node, notes),
                b"layers" => (written.layer, written.mask) = self.layers.drawn_and_mask(word),
                b"solder_mask_margin" => written.mask_margin = first_length(word),
                b"net" => written.net = self.nets.find(word, notes),
                _ => notes.unknown(word),
            }
        }
        written
    }

    /// `None` when a point is missing.
    fn shape_kind(&self, node: Node<'a>, written: &Written<'a>, notes: &mut Notes<'a>) -> Option<ShapeKind> {
        // The words are the same after `gr_` and `fp_`.
        Some(match node.head().get(3..)? {
            b"line" | b"vector" => ShapeKind::Line {
                start: written.start?,
                end: written.end?,
            },
            b"arc" if self.version <= 20210925 && written.mid.is_none() => {
                // Old arcs give the centre, then the start, then how far they go clockwise.
                ShapeKind::Arc(old_arc(written.start?, written.end?, written.angle?))
            }
            b"arc" => ShapeKind::Arc(Arc3 {
                start: written.start?,
                mid: written.mid?,
                end: written.end?,
            }),
            b"circle" => {
                let centre = written.centre?;
                ShapeKind::Circle {
                    centre,
                    radius: centre.distance(written.end?).round() as Nm,
                }
            }
            b"rect" => ShapeKind::Rect {
                a: written.start?,
                b: written.end?,
                radius: written.radius,
            },
            b"poly" => {
                let corners = points(written.corners?, notes);
                if corners.is_empty() {
                    return None;
                }
                ShapeKind::Polygon(vec![corners])
            }
            b"curve" => ShapeKind::Bezier(points(written.corners?, notes).try_into().ok()?),
            _ => return None,
        })
    }
}

/// A solid line that stands in for part of `src`.
pub(super) fn line(start: Point, end: Point, width: Nm, layer: LayerId, src: Node) -> Shape {
    Shape {
        kind: ShapeKind::Line { start, end },
        width,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer,
        net: NetId::NONE,
        src: Some(src.id()),
    }
}

fn old_arc(centre: Point, start: Point, angle: f64) -> Arc3 {
    let after = |turn: f64| (start - centre).rotated(-turn) + centre;
    Arc3 {
        start,
        mid: after(angle / 2.0),
        end: after(angle),
    }
}

/// `(fill yes)` in newer files and `(fill (type solid))` in older ones.
fn fill(node: Node) -> Fill {
    let value = node
        .args()
        .find_map(|value| if value.is_list() { value.arg(0) } else { Some(value) });
    match value.map_or(&b""[..], Node::raw) {
        b"yes" | b"solid" => Fill::Solid,
        b"hatch" => Fill::Hatch,
        b"reverse_hatch" => Fill::ReverseHatch,
        b"cross_hatch" => Fill::CrossHatch,
        _ => Fill::None,
    }
}
