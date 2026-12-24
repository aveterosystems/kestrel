//! Pads.

use std::sync::Arc;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Pad, PadJoining, PadKind, PadShape, Point, Shape};

use super::margins::Margins;
use super::pours::read_join;
use super::reader::Reader;
use super::rings::Rings;
use crate::Node;
use crate::notes::Notes;
use crate::values::{angle, first_length, first_number, pair, point, raw_arg, shared_text};

/// What the words of a pad say, before they are put together.
struct Written<'a> {
    at: Point,
    angle: f64,
    size: (Nm, Nm),
    offset: Point,
    drill: Option<(Nm, Nm)>,
    layers: LayerSet,
    net: NetId,
    function: Option<Arc<str>>,
    clearance: Option<Nm>,
    joining: PadJoining,
    margins: Margins,
    rings: Rings,
    round_ratio: f64,
    chamfer_ratio: f64,
    /// Which corners are cut, top left first and then clockwise.
    cut_corners: [bool; 4],
    rect_delta: Point,
    /// Whether a pad of a shape of its own is built on a box instead of a circle.
    rect_anchor: bool,
    primitives: Option<Node<'a>>,
}

impl<'a> Reader<'a> {
    /// `margins` are those of the footprint.
    pub fn pad(&self, node: Node<'a>, margins: &Margins, notes: &mut Notes<'a>) -> (Pad, Rings) {
        let kind = pad_kind(node, notes);
        let mut written = self.read_pad(node, notes);
        if written.size.0 <= 0 || written.size.1 <= 0 {
            notes.problem("a pad without a size, which was made 1 µm wide", node);
            written.size = (1000, 1000);
        }
        if matches!(kind, PadKind::Smd | PadKind::Edge) {
            written.drill = None;
        }
        if kind == PadKind::Unplated && is_all_hole(raw_arg(node, 2), &written) {
            written.layers.0 &= !self.layers.copper().0;
        }
        let shape = self.pad_shape(node, &written, notes);
        if self.version <= 20211014 && matches!(shape, PadShape::Custom { rect: false, .. }) {
            // Until KiCad 6 these had upright spokes.
            written.joining.spoke_angle.get_or_insert(90.0);
        }
        let margins = written.margins.or(margins);
        let pad = Pad {
            number: node.arg(0).map(shared_text).unwrap_or_default(),
            kind,
            shape,
            at: written.at,
            angle: written.angle.rem_euclid(360.0),
            size: written.size,
            offset: written.offset,
            drill: written.drill,
            layers: written.layers,
            net: written.net,
            function: written.function,
            mask_margin: margins.mask,
            paste_margin: margins.paste,
            paste_ratio: margins.paste_ratio,
            clearance: written.clearance,
            joining: written.joining,
            src: Some(node.id()),
        };
        (pad, written.rings)
    }

    fn read_pad(&self, node: Node<'a>, notes: &mut Notes<'a>) -> Written<'a> {
        let mut written = Written::default();
        for word in node.args().skip(3) {
            match word.word() {
                b"at" => {
                    written.at = point(word).unwrap_or_default();
                    written.angle = angle(word);
                }
                // Boards from other programs may have a height below zero.
                b"size" => written.size = pair(word).map_or((0, 0), |(w, h)| (w.abs(), h.abs())),
                b"rect_delta" => written.rect_delta = point(word).unwrap_or_default(),
                b"drill" => {
                    let mut sizes = word.args().filter_map(Node::length);
                    let first = sizes.next();
                    written.drill = first.map(|width| (width, sizes.next().unwrap_or(width)));
                    written.offset = word.get("offset").and_then(point).unwrap_or_default();
                }
                b"layers" => written.layers = self.layers.all_in(word),
                b"net" => written.net = self.nets.find(word, notes),
                b"pinfunction" => written.function = word.arg(0).map(shared_text),
                b"roundrect_rratio" => written.round_ratio = first_number(word).unwrap_or(0.25),
                b"chamfer_ratio" => written.chamfer_ratio = first_number(word).unwrap_or(0.0),
                b"chamfer" => {
                    let corners = ["top_left", "top_right", "bottom_right", "bottom_left"];
                    written.cut_corners = corners.map(|corner| word.has(corner));
                }
                b"options" => read_options(word, &mut written, notes),
                b"primitives" => written.primitives = Some(word),
                b"clearance" => written.clearance = self.own_value(first_length(word)),
                b"zone_connect" => written.joining.join = read_join(word),
                b"thermal_gap" => written.joining.gap = above_zero(word),
                b"thermal_width" | b"thermal_bridge_width" => written.joining.spoke_width = above_zero(word),
                b"thermal_bridge_angle" => written.joining.spoke_angle = first_number(word),
                b"pintype" | b"locked" => {}
                b"teardrops"
                | b"padstack"
                | b"backdrill"
                | b"tertiary_drill"
                | b"front_post_machining"
                | b"back_post_machining"
                | b"property"
                | b"tenting"
                | b"die_length"
                | b"die_delay" => notes.left_out(word),
                _ if Margins::is_margin(word) => written.margins.read(word, self),
                _ => written.rings.read(word, &self.layers, notes),
            }
        }
        written
    }

    fn pad_shape(&self, node: Node<'a>, written: &Written<'a>, notes: &mut Notes<'a>) -> PadShape {
        let name = raw_arg(node, 2);
        if written.chamfer_ratio > 0.0 || written.cut_corners != [false; 4] {
            return PadShape::Chamfered {
                ratio: written.chamfer_ratio,
                round: if name == b"roundrect" { written.round_ratio } else { 0.0 },
                corners: written.cut_corners,
            };
        }
        match name {
            b"circle" => PadShape::Circle,
            b"rect" => PadShape::Rect,
            b"oval" => PadShape::Oval,
            b"roundrect" => PadShape::RoundRect {
                ratio: written.round_ratio,
            },
            b"trapezoid" => PadShape::Trapezoid {
                delta: written.rect_delta,
            },
            b"custom" => PadShape::Custom {
                rect: written.rect_anchor,
                parts: self.pad_parts(written, notes),
            },
            _ => {
                notes.problem("a pad of an unknown shape", node);
                PadShape::Rect
            }
        }
    }

    /// The drawings a pad of a shape of its own is made of.
    fn pad_parts(&self, written: &Written<'a>, notes: &mut Notes<'a>) -> Vec<Shape> {
        let layer = written.layers.iter().next().unwrap_or(LayerId(0));
        let mut parts = Vec::new();
        for drawing in written.primitives.into_iter().flat_map(Node::args) {
            match drawing.head() {
                // These only say where the number and the spokes go.
                b"gr_bbox" | b"gr_vector" => notes.left_out(drawing),
                _ => parts.extend(self.shapes(drawing, Some(layer), notes)),
            }
        }
        parts
    }
}

impl Default for Written<'_> {
    fn default() -> Self {
        Self {
            at: Point::ZERO,
            angle: 0.0,
            size: (0, 0),
            offset: Point::ZERO,
            drill: None,
            layers: LayerSet::default(),
            net: NetId::NONE,
            function: None,
            clearance: None,
            joining: PadJoining::default(),
            margins: Margins::default(),
            rings: Rings::default(),
            // What KiCad takes when the file does not say.
            round_ratio: 0.25,
            chamfer_ratio: 0.0,
            cut_corners: [false; 4],
            rect_delta: Point::ZERO,
            rect_anchor: false,
            primitives: None,
        }
    }
}

fn pad_kind<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> PadKind {
    match raw_arg(node, 1) {
        b"smd" => PadKind::Smd,
        b"connect" => PadKind::Edge,
        b"np_thru_hole" => PadKind::Unplated,
        b"thru_hole" => PadKind::Through,
        _ => {
            notes.problem("a pad of an unknown kind", node);
            PadKind::Smd
        }
    }
}

/// The options of a pad of a shape of its own.
fn read_options<'a>(node: Node<'a>, written: &mut Written, notes: &mut Notes<'a>) {
    for option in node.args() {
        match option.head() {
            b"anchor" => written.rect_anchor = option.has("rect"),
            b"clearance" => written.joining.hull = option.has("convexhull"),
            _ => notes.unknown(option),
        }
    }
}

/// Zero stands for no wish of its own.
fn above_zero(node: Node) -> Option<Nm> {
    first_length(node).filter(|&length| length > 0)
}

/// Whether the hole is as large as the pad, which leaves no copper.
fn is_all_hole(shape: &[u8], written: &Written) -> bool {
    let Some(drill) = written.drill else { return false };
    let size = written.size;
    written.offset == Point::ZERO
        && matches!(shape, b"circle" | b"oval")
        && drill.0 >= size.0
        && (drill.1 >= size.1 || shape == b"circle")
}
