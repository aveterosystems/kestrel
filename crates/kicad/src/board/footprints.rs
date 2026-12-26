//! Footprints, with everything in them.

use std::sync::Arc;

use ecad_model::{Footprint, FootprintFlags, Layer, LayerSet, Placement, Property, Side, Text};

use super::items::Items;
use super::layers::LayerTable;
use super::margins::Margins;
use super::models::read_model;
use super::nets::NetTable;
use super::pours::read_join;
use super::reader::{Frame, Reader};
use crate::Node;
use crate::notes::Notes;
use crate::values::{angle, first_length, first_raw, first_text, point, shared_text};

/// Reads the footprint in a library's file, as it would be on a board with these layers. What is on none of
/// them is left out.
pub(crate) fn read_footprint(node: Node, version: u32, layers: &[Layer]) -> Option<Footprint> {
    let reader = Reader {
        version,
        layers: LayerTable::of(layers),
        nets: NetTable::default(),
        mask_margin: 0,
    };
    let mut items = Items::default();
    reader.footprint(node, &mut items);
    items.footprints.pop().map(|(footprint, _)| footprint)
}

impl<'a> Reader<'a> {
    pub fn footprint(&self, node: Node<'a>, items: &mut Items<'a>) {
        let mut footprint = self.placed_footprint(node);
        let frame = Frame {
            place: footprint.place,
            in_footprint: true,
        };
        // Pads may come before the margins they take from the footprint.
        let mut margins = Margins::default();
        node.args()
            .filter(|word| Margins::is_margin(*word))
            .for_each(|word| margins.read(word, self));
        // Drawn items go through the same code as on the board, so they need a place of their own.
        let mut inner = Items::default();
        let mut rings = Vec::new();
        for word in node.args().skip(1) {
            match word.word() {
                b"pad" => {
                    let (pad, pad_rings) = self.pad(word, &margins, &mut inner.notes);
                    footprint.pads.push(pad);
                    rings.push(pad_rings);
                }
                b"zone" => self.zone(word, &mut inner),
                _ if Margins::is_margin(word) || self.detail(word, &mut footprint, &frame, &mut inner.notes) => {}
                _ => self.drawing(word, &frame, &mut inner),
            }
        }
        self.settle_old(node, &mut footprint);
        footprint.shapes = inner.shapes;
        footprint.texts.append(&mut inner.texts);
        set_private_apart(&mut footprint);
        footprint.zones = inner.zones;
        items.notes.merge(inner.notes);
        items.footprints.push((footprint, rings));
    }

    /// The footprint before anything in it is read.
    fn placed_footprint(&self, node: Node<'a>) -> Footprint {
        let at = node.get("at");
        // KiCad goes by the last where a file has more than one.
        let layer = node.all("layer").last().and_then(|layer| self.layers.only_in(layer));
        let on_bottom = layer.is_some_and(|layer| self.layers.is_bottom(layer));
        Footprint {
            library: node
                .arg(0)
                .filter(|n| !n.is_list())
                .map(shared_text)
                .unwrap_or_default(),
            place: Placement {
                at: at.and_then(point).unwrap_or_default(),
                angle: at.map_or(0.0, angle),
            },
            side: if on_bottom { Side::Bottom } else { Side::Top },
            src: Some(node.id()),
            ..Footprint::default()
        }
    }

    /// Takes in a word about the footprint itself. Says whether it was one.
    fn detail(&self, word: Node<'a>, footprint: &mut Footprint, frame: &Frame, notes: &mut Notes<'a>) -> bool {
        match word.word() {
            b"uuid" | b"tstamp" => footprint.uuid = first_text(word),
            b"locked" => footprint.locked = word.is_on(),
            b"descr" => footprint.description = word.arg(0).map(shared_text),
            b"path" => footprint.path = word.arg(0).map(shared_text),
            b"property" => self.property(word, footprint, frame, notes),
            b"sheetname" => set_property(footprint, "Sheetname", first_text(word), None),
            b"sheetfile" => set_property(footprint, "Sheetfile", first_text(word), None),
            b"fp_text" => self.footprint_text(word, footprint, frame, notes),
            b"clearance" => footprint.clearance = self.own_value(first_length(word)),
            b"zone_connect" => footprint.pad_join = read_join(word),
            b"attr" => read_flags(word, &mut footprint.flags, notes),
            b"net_tie_pad_groups" => footprint.net_ties.extend(word.args().map(|group| {
                let names = group.text();
                names.split(',').map(|name| name.trim().into()).collect()
            })),
            b"jumper_pad_groups" => {
                let numbers = |group: Node<'a>| group.children().map(shared_text).collect();
                footprint.joined_pads = word.args().filter(|group| group.is_list()).map(numbers).collect();
            }
            b"duplicate_pad_numbers_are_jumpers" => footprint.same_numbers_join = word.is_on(),
            b"private_layers" => footprint.private.layers = self.layers.all_in(word),
            b"model" => footprint.models.push(read_model(word, notes)),
            b"at" | b"layer" | b"tags" | b"placed" | b"autoplace_cost90" | b"autoplace_cost180" | b"embedded_fonts" => {
            }
            b"stackup" | b"units" | b"thermal_width" | b"thermal_gap" | b"group" | b"embedded_files"
            | b"component_classes" => notes.left_out(word),
            // `variants::footprints` reads these, as the board keeps them.
            b"variant" => {}
            _ => return false,
        }
        true
    }

    /// Fills in what older versions said in another way, or not at all.
    fn settle_old(&self, node: Node<'a>, footprint: &mut Footprint) {
        if self.version < 20200826 && node.get("attr").is_none() {
            footprint.flags.through_hole = true;
        }
        let tags = node.all("tags").last().map(first_text).unwrap_or_default();
        if self.version <= 20220815 && tags.starts_with("net tie") {
            let numbers = footprint.pads.iter().map(|pad| pad.number.clone());
            footprint.net_ties.push(numbers.collect());
        }
    }

    fn property(&self, node: Node<'a>, footprint: &mut Footprint, frame: &Frame, notes: &mut Notes<'a>) {
        let (Some(name), Some(value)) = (node.arg(0), node.arg(1)) else {
            notes.problem("a property without a name and value", node);
            return;
        };
        // Before KiCad 8 only the reference and value were drawn, and those were not properties.
        let drawn = self.version >= 20230620 && node.get("layer").is_some();
        let value = self.words(value);
        let text = drawn.then(|| self.text(node, value.clone(), frame, notes)).flatten();
        set_property(footprint, &name.text(), value, text);
    }

    fn footprint_text(&self, node: Node<'a>, footprint: &mut Footprint, frame: &Frame, notes: &mut Notes<'a>) {
        let value = node
            .args()
            .skip(1)
            .find(|v| !v.is_list() && !matches!(v.raw(), b"locked"));
        let value = value.map(|v| self.words(v)).unwrap_or_default();
        let value: Arc<str> = value.replace("%V", "${VALUE}").replace("%R", "${REFERENCE}").into();
        let text = self.text(node, value.clone(), frame, notes);
        match first_raw(node) {
            b"reference" => set_property(footprint, "Reference", value, text),
            b"value" => set_property(footprint, "Value", value, text),
            _ => footprint.texts.extend(text),
        }
    }
}

/// Takes what is on private layers off the board. KiCad still plots the reference and the value there.
fn set_private_apart(footprint: &mut Footprint) {
    let Footprint {
        private,
        shapes,
        texts,
        properties,
        ..
    } = footprint;
    if private.layers == LayerSet::default() {
        return;
    }
    let layers = private.layers;
    private.shapes = shapes.extract_if(.., |s| layers.contains(s.layer)).collect();
    private.texts = texts.extract_if(.., |t| layers.contains(t.layer)).collect();
    let fields = properties
        .iter_mut()
        .filter(|p| !matches!(&*p.name, "Reference" | "Value"));
    for text in fields.filter_map(|p| p.text.as_mut()) {
        text.visible &= !layers.contains(text.layer);
    }
}

fn read_flags<'a>(node: Node<'a>, flags: &mut FootprintFlags, notes: &mut Notes<'a>) {
    for flag in node.args() {
        match flag.raw() {
            b"smd" => flags.smd = true,
            b"through_hole" => flags.through_hole = true,
            b"board_only" => flags.board_only = true,
            b"exclude_from_pos_files" => flags.not_in_positions = true,
            b"exclude_from_bom" => flags.not_in_bom = true,
            b"dnp" => flags.do_not_fit = true,
            b"virtual" => (flags.not_in_positions, flags.not_in_bom) = (true, true),
            b"allow_missing_courtyard" | b"allow_soldermask_bridges" => notes.left_out(flag),
            _ => notes.unknown(flag),
        }
    }
}

fn set_property(footprint: &mut Footprint, name: &str, value: Arc<str>, text: Option<Text>) {
    match footprint.properties.iter_mut().find(|p| &*p.name == name) {
        Some(property) => (property.value, property.text) = (value, text),
        None => footprint.properties.push(Property {
            name: name.into(),
            value,
            text,
        }),
    }
}
