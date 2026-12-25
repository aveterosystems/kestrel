//! What the copper of a pad looks like, on all layers or on some.

use ecad_model::{LayerId, LayerSet, Nm, PadLook, PadShape, Point, Shape};

use super::reader::Reader;
use crate::Node;
use crate::notes::Notes;
use crate::values::{first_number, pair, point, raw_arg};

/// The layer a pad or via itself speaks of.
pub(super) const FRONT: LayerId = LayerId(0);

/// What the words about it say, before they are put together.
pub(super) struct Look<'a> {
    /// What the file calls its shape.
    pub name: &'a [u8],
    pub size: (Nm, Nm),
    pub offset: Point,
    round_ratio: f64,
    chamfer_ratio: f64,
    /// Which corners are cut, top left first and then clockwise.
    cut_corners: [bool; 4],
    rect_delta: Point,
    /// Whether a pad of a shape of its own is built on a box instead of a circle.
    rect_anchor: bool,
    /// Zones avoid a pad of a shape of its own as a whole.
    pub hull: bool,
    primitives: Option<Node<'a>>,
}

impl<'a> Look<'a> {
    /// Takes in a word, or says that it is about something else.
    pub fn read(&mut self, word: Node<'a>, notes: &mut Notes<'a>) -> bool {
        match word.word() {
            // Boards from other programs may have a height below zero.
            b"size" => self.size = pair(word).map_or((0, 0), |(w, h)| (w.abs(), h.abs())),
            b"rect_delta" => self.rect_delta = point(word).unwrap_or_default(),
            b"roundrect_rratio" => self.round_ratio = first_number(word).unwrap_or(0.25),
            b"chamfer_ratio" => self.chamfer_ratio = first_number(word).unwrap_or(0.0),
            b"chamfer" => {
                let corners = ["top_left", "top_right", "bottom_right", "bottom_left"];
                self.cut_corners = corners.map(|corner| word.has(corner));
            }
            b"options" => read_options(word, self, notes),
            b"primitives" => self.primitives = Some(word),
            _ => return false,
        }
        true
    }
}

impl Default for Look<'_> {
    fn default() -> Self {
        Self {
            name: b"",
            size: (0, 0),
            offset: Point::ZERO,
            // What KiCad takes when the file does not say.
            round_ratio: 0.25,
            chamfer_ratio: 0.0,
            cut_corners: [false; 4],
            rect_delta: Point::ZERO,
            rect_anchor: false,
            hull: false,
            primitives: None,
        }
    }
}

impl<'a> Reader<'a> {
    /// What a padstack says about the layers that differ from the front.
    pub fn pad_looks(&self, stack: Node<'a>, notes: &mut Notes<'a>) -> Vec<PadLook> {
        let mut looks = Vec::new();
        for part in stack.args().filter(|part| part.head() == b"layer") {
            let layers = self.layers.in_padstack(part);
            let mut look = Look::default();
            for word in part.args().skip(1) {
                match word.word() {
                    b"shape" => look.name = raw_arg(word, 0),
                    b"offset" => look.offset = point(word).unwrap_or_default(),
                    // KiCad reads these and then asks for those of the front.
                    b"clearance"
                    | b"tenting"
                    | b"zone_connect"
                    | b"thermal_gap"
                    | b"thermal_bridge_width"
                    | b"thermal_bridge_angle" => {}
                    _ if look.read(word, notes) => {}
                    _ => notes.unknown(word),
                }
            }
            if layers != LayerSet::default() && look.size.0 > 0 && look.size.1 > 0 {
                looks.push(PadLook {
                    layers,
                    shape: self.pad_shape(part, &look, notes),
                    size: look.size,
                    offset: look.offset,
                });
            }
        }
        looks
    }

    /// `node` is where to point at when the shape is unknown.
    pub fn pad_shape(&self, node: Node<'a>, look: &Look<'a>, notes: &mut Notes<'a>) -> PadShape {
        if look.chamfer_ratio > 0.0 || look.cut_corners != [false; 4] {
            return PadShape::Chamfered {
                ratio: look.chamfer_ratio,
                round: if look.name == b"roundrect" {
                    look.round_ratio
                } else {
                    0.0
                },
                corners: look.cut_corners,
            };
        }
        match look.name {
            b"circle" => PadShape::Circle,
            b"rect" => PadShape::Rect,
            b"oval" => PadShape::Oval,
            b"roundrect" => PadShape::RoundRect {
                ratio: look.round_ratio,
            },
            b"trapezoid" => PadShape::Trapezoid { delta: look.rect_delta },
            b"custom" => PadShape::Custom {
                rect: look.rect_anchor,
                parts: self.pad_parts(look, notes),
            },
            _ => {
                notes.problem("a pad of an unknown shape", node);
                PadShape::Rect
            }
        }
    }

    /// The drawings a pad of a shape of its own is made of.
    fn pad_parts(&self, look: &Look<'a>, notes: &mut Notes<'a>) -> Vec<Shape> {
        let mut parts = Vec::new();
        for drawing in look.primitives.into_iter().flat_map(Node::args) {
            match drawing.head() {
                // These only say where the number and the spokes go.
                b"gr_bbox" | b"gr_vector" => notes.left_out(drawing),
                _ => parts.extend(self.shapes(drawing, Some(FRONT), notes)),
            }
        }
        parts
    }
}

/// The options of a pad of a shape of its own.
fn read_options<'a>(node: Node<'a>, look: &mut Look, notes: &mut Notes<'a>) {
    for option in node.args() {
        match option.head() {
            b"anchor" => look.rect_anchor = option.has("rect"),
            b"clearance" => look.hull = option.has("convexhull"),
            _ => notes.unknown(option),
        }
    }
}
