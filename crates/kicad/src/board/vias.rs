//! Vias.

use ecad_model::{LayerId, LayerSet, NetId, Via, ViaKind};

use super::items::Items;
use super::reader::Reader;
use super::rings::Rings;
use crate::Node;
use crate::notes::Notes;
use crate::values::{first_length, point};

impl<'a> Reader<'a> {
    pub fn via(&self, node: Node<'a>, items: &mut Items<'a>) {
        let notes = &mut items.notes;
        let (mut at, mut size, mut drill, mut net, mut locked) = (None, None, 0, NetId::NONE, false);
        let (mut kind, mut ends, mut rings) = (ViaKind::Through, LayerSet::default(), Rings::default());
        for word in node.args() {
            match word.word() {
                b"blind" => kind = ViaKind::Blind,
                b"buried" => kind = ViaKind::Buried,
                b"micro" => kind = ViaKind::Micro,
                b"at" => at = point(word),
                b"size" => size = first_length(word),
                b"drill" => drill = first_length(word).unwrap_or(0),
                b"layers" => ends = self.layers.all_in(word),
                b"net" => net = self.nets.find(word, notes),
                b"locked" => locked = word.is_on(),
                b"free" => {}
                // Tented is usual, and the others are not.
                b"tenting" if !says_for_a_side(word, b"no") => {}
                b"covering" | b"plugging" | b"filling" | b"capping" if !says_for_a_side(word, b"yes") => {}
                b"tenting"
                | b"covering"
                | b"plugging"
                | b"filling"
                | b"capping"
                | b"teardrops"
                | b"padstack"
                | b"backdrill"
                | b"tertiary_drill"
                | b"front_post_machining"
                | b"back_post_machining" => notes.left_out(word),
                _ => rings.read(word, &self.layers, notes),
            }
        }
        let (Some(at), Some(size)) = (at, size) else {
            notes.problem("a via without a place or size", node);
            return;
        };
        let span = self.via_span(kind, ends, node, notes);
        let copper = self.layers.copper();
        let pads = copper.iter().filter(|l| (span.0..=span.1).contains(l)).collect();
        let via = Via {
            at,
            size,
            drill,
            kind,
            span,
            pads,
            net,
            locked,
            src: Some(node.id()),
        };
        items.vias.push((via, rings));
    }

    /// The copper layers a via runs between.
    fn via_span(&self, kind: ViaKind, ends: LayerSet, node: Node<'a>, notes: &mut Notes<'a>) -> (LayerId, LayerId) {
        let mut ends = ends.iter().filter(|&l| self.layers.is_copper(l));
        match (kind, ends.next(), ends.next()) {
            (ViaKind::Through, ..) => self.layers.outer_copper(),
            (_, Some(upper), Some(lower)) => (upper, lower),
            _ => {
                notes.problem("a via that does not say which layers it joins", node);
                self.layers.outer_copper()
            }
        }
    }
}

/// Whether a setting such as `(tenting (front yes) (back no))` has `value` for either side.
pub(super) fn says_for_a_side(node: Node, value: &[u8]) -> bool {
    node.args()
        .any(|n| n.raw() == value || n.arg(0).is_some_and(|v| v.raw() == value))
}
