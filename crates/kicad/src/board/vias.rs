//! Vias.

use ecad_model::{Cover, LayerId, LayerSet, NetId, Nm, Teardrop, Via, ViaKind};

use super::covers::read_cover;
use super::items::Items;
use super::looks::FRONT;
use super::reader::Reader;
use super::rings::Rings;
use super::teardrops::read_teardrop;
use crate::Node;
use crate::notes::Notes;
use crate::values::{first_length, point};

impl<'a> Reader<'a> {
    pub fn via(&self, node: Node<'a>, items: &mut Items<'a>) {
        let notes = &mut items.notes;
        let (mut at, mut size, mut drill, mut net) = (None, None, 0, NetId::NONE);
        let (mut free, mut locked, mut cover) = (false, false, Cover::default());
        let (mut others, mut machining, mut teardrop) = (Vec::new(), None, Teardrop::default());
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
                b"free" => free = word.is_on(),
                b"padstack" => others = self.via_sizes(word),
                b"teardrops" => teardrop = read_teardrop(word),
                _ if read_cover(word, &mut cover) || self.machining(word, &mut machining) => {}
                _ => rings.read(word, &self.layers, notes),
            }
        }
        let (Some(at), Some(mut size)) = (at, size) else {
            notes.problem("a via without a place or size", node);
            return;
        };
        let span = self.via_span(kind, ends, node, notes);
        let copper = self.layers.copper();
        let mut pads: LayerSet = copper.iter().filter(|l| (span.0..=span.1).contains(l)).collect();
        if let Some(n) = others.iter().position(|(layers, _)| layers.contains(FRONT)) {
            size = others.remove(n).1;
        }
        // A width of zero is KiCad's way to leave a pad out.
        let bare = others.iter().filter(|(_, size)| *size <= 0);
        pads.0 &= !bare.fold(0, |all, (layers, _)| all | layers.0);
        let via = Via {
            at,
            size,
            others,
            drill,
            machining,
            kind,
            span,
            pads,
            net,
            free,
            cover,
            teardrop,
            locked,
            src: Some(node.id()),
        };
        items.vias.push((via, rings));
    }

    /// Its width on the layers that a padstack speaks of.
    fn via_sizes(&self, stack: Node<'a>) -> Vec<(LayerSet, Nm)> {
        let layers = stack.args().filter(|part| part.head() == b"layer");
        let sizes = layers.filter_map(|part| Some((self.layers.in_padstack(part), first_length(part.get("size")?)?)));
        sizes.filter(|(layers, _)| layers.0 != 0).collect()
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
