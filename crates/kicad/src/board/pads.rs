//! Pads.

use std::sync::Arc;

use ecad_model::{
    LayerSet, Machining, NetId, Nm, Pad, PadJoining, PadKind, PadLook, PadShape, PadUse, Point, Teardrop,
};

use super::looks::{FRONT, Look};
use super::margins::Margins;
use super::pours::read_join;
use super::reader::Reader;
use super::rings::Rings;
use super::teardrops::read_teardrop;
use crate::Node;
use crate::notes::Notes;
use crate::values::{angle, first_length, first_number, first_raw, point, raw_arg, shared_text};

/// What the words of a pad say, before they are put together.
#[derive(Default)]
struct Written<'a> {
    at: Point,
    angle: f64,
    look: Look<'a>,
    used_as: PadUse,
    others: Vec<PadLook>,
    drill: Option<(Nm, Nm)>,
    machining: Option<Box<Machining>>,
    layers: LayerSet,
    net: NetId,
    function: Option<Arc<str>>,
    pin_type: Arc<str>,
    clearance: Option<Nm>,
    joining: PadJoining,
    teardrop: Teardrop,
    margins: Margins,
    rings: Rings,
}

impl<'a> Reader<'a> {
    /// `margins` are those of the footprint.
    pub fn pad(&self, node: Node<'a>, margins: &Margins, notes: &mut Notes<'a>) -> (Pad, Rings) {
        let kind = pad_kind(node, notes);
        let mut written = self.read_pad(node, notes);
        if written.look.size.0 <= 0 || written.look.size.1 <= 0 {
            notes.problem("a pad without a size, which was made 1 µm wide", node);
            written.look.size = (1000, 1000);
        }
        if matches!(kind, PadKind::Smd | PadKind::Edge) {
            written.drill = None;
        }
        if kind == PadKind::Unplated && is_all_hole(&written) {
            written.layers.0 &= !self.layers.copper().0;
        }
        written.joining.hull = written.look.hull;
        let shape = self.pad_shape(node, &written.look, notes);
        if self.version <= 20211014 && matches!(shape, PadShape::Custom { rect: false, .. }) {
            // Until KiCad 6 these had upright spokes.
            written.joining.spoke_angle.get_or_insert(90.0);
        }
        let margins = written.margins.or(margins);
        let mut pad = Pad {
            number: node.arg(0).map(shared_text).unwrap_or_default(),
            kind,
            used_as: written.used_as,
            shape,
            at: written.at,
            angle: written.angle.rem_euclid(360.0),
            size: written.look.size,
            offset: written.look.offset,
            others: written.others,
            drill: written.drill,
            machining: written.machining,
            layers: written.layers,
            net: written.net,
            function: written.function,
            pin_type: written.pin_type,
            mask_margin: margins.mask,
            paste_margin: margins.paste,
            paste_ratio: margins.paste_ratio,
            clearance: written.clearance,
            joining: written.joining,
            teardrop: written.teardrop,
            src: Some(node.id()),
        };
        if let Some(n) = pad.others.iter().position(|look| look.layers.contains(FRONT)) {
            let front = pad.others.remove(n);
            (pad.shape, pad.size, pad.offset) = (front.shape, front.size, front.offset);
        }
        (pad, written.rings)
    }

    fn read_pad(&self, node: Node<'a>, notes: &mut Notes<'a>) -> Written<'a> {
        let mut written = Written::default();
        written.look.name = raw_arg(node, 2);
        for word in node.args().skip(3) {
            match word.word() {
                b"at" => {
                    written.at = point(word).unwrap_or_default();
                    written.angle = angle(word);
                }
                b"drill" => {
                    let mut sizes = word.args().filter_map(Node::length);
                    let first = sizes.next();
                    written.drill = first.map(|width| (width, sizes.next().unwrap_or(width)));
                    written.look.offset = word.get("offset").and_then(point).unwrap_or_default();
                }
                b"layers" => written.layers = self.layers.all_in(word),
                b"net" => written.net = self.nets.find(word, notes),
                b"pinfunction" => written.function = word.arg(0).map(shared_text),
                b"padstack" => written.others = self.pad_looks(word, notes),
                b"clearance" => written.clearance = self.own_value(first_length(word)),
                b"zone_connect" => written.joining.join = read_join(word),
                b"thermal_gap" => written.joining.gap = above_zero(word),
                b"thermal_width" | b"thermal_bridge_width" => written.joining.spoke_width = above_zero(word),
                b"thermal_bridge_angle" => written.joining.spoke_angle = first_number(word),
                b"pintype" => written.pin_type = word.arg(0).map(shared_text).unwrap_or_default(),
                b"property" => written.used_as = pad_use(word),
                // KiCad covers pads as it does without the second.
                b"locked" | b"tenting" => {}
                b"teardrops" => written.teardrop = read_teardrop(word),
                b"die_length" | b"die_delay" => notes.left_out(word),
                _ if self.machining(word, &mut written.machining) => {}
                _ if written.look.read(word, notes) => {}
                _ if Margins::is_margin(word) => written.margins.read(word, self),
                _ => written.rings.read(word, &self.layers, notes),
            }
        }
        written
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

/// The words KiCad has for what a pad is for.
pub(crate) const PAD_USES: [(&str, PadUse); 8] = [
    ("pad_prop_bga", PadUse::Bga),
    ("pad_prop_fiducial_glob", PadUse::GlobalFiducial),
    ("pad_prop_fiducial_loc", PadUse::LocalFiducial),
    ("pad_prop_testpoint", PadUse::TestPoint),
    ("pad_prop_heatsink", PadUse::Heatsink),
    ("pad_prop_castellated", PadUse::Castellated),
    ("pad_prop_mechanical", PadUse::Mechanical),
    ("pad_prop_pressfit", PadUse::PressFit),
];

fn pad_use(property: Node) -> PadUse {
    let is_word = |(word, _): &&(&str, PadUse)| word.as_bytes() == first_raw(property);
    PAD_USES
        .iter()
        .find(is_word)
        .map_or(PadUse::Plain, |(_, used_as)| *used_as)
}

/// Zero stands for no wish of its own.
fn above_zero(node: Node) -> Option<Nm> {
    first_length(node).filter(|&length| length > 0)
}

/// Whether the hole is as large as the pad, which leaves no copper.
fn is_all_hole(written: &Written) -> bool {
    let Some(drill) = written.drill else { return false };
    let Look { size, offset, name, .. } = written.look;
    offset == Point::ZERO
        && matches!(name, b"circle" | b"oval")
        && drill.0 >= size.0
        && (drill.1 >= size.1 || name == b"circle")
}
