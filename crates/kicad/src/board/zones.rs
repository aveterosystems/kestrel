//! Zones: areas that are filled with copper, and areas with rules of their own.

use std::sync::Arc;

use ecad_model::{Keepout, LayerSet, MM, NetId, PadJoin, Zone, ZoneFill};

use super::items::Items;
use super::pours::{hatch_offsets, read_pour};
use super::reader::Reader;
use crate::Node;
use crate::notes::Notes;
use crate::values::{first_length, first_raw, first_text, points, shared_text, unquoted};

impl<'a> Reader<'a> {
    pub fn zone(&self, node: Node<'a>, items: &mut Items<'a>) {
        let notes = &mut items.notes;
        let mut zone = usual_zone(node);
        for word in node.args() {
            self.zone_word(word, &mut zone, notes);
        }
        if let Some(fill) = node.get("fill") {
            zone.pour = read_pour(fill, hatch_offsets(node, |layer| self.layers.only_in(layer)));
        }
        if zone.outline.is_empty() {
            notes.problem("a zone without an outline", node);
            return;
        }
        let has_net = zone.keepout.is_none() && zone.layers.0 & self.layers.copper().0 != 0;
        let name = node.all("net_name").last().and_then(|n| n.arg(0));
        if !has_net {
            zone.net = NetId::NONE;
        } else if let Some(name) = name.filter(|n| !unquoted(n.raw()).is_empty()) {
            // Zones that give a name as well as a number go by the name.
            zone.net = self.nets.named(name).unwrap_or(zone.net);
        }
        let has_old_strokes = self.version < 20250210 && node.all("filled_areas_thickness").all(Node::is_on);
        if has_old_strokes && !zone.fills.is_empty() && zone.keepout.is_none() {
            notes.approximate("a zone's copper from before KiCad 6, without the line round it", node);
        }
        // KiCad goes by the lines only when there is nothing else.
        if zone.fills.is_empty() && node.get("fill_segments").is_some() {
            notes.approximate("a zone's copper from before KiCad 5, which was drawn with lines", node);
        }
        items.zones.push(Arc::new(zone));
    }

    fn zone_word(&self, word: Node<'a>, zone: &mut Zone, notes: &mut Notes<'a>) {
        match word.word() {
            b"net" => zone.net = self.nets.find(word, notes),
            b"layer" | b"layers" => zone.layers = self.layers.all_in(word),
            b"name" => zone.name = word.arg(0).map(shared_text).filter(|name| !name.is_empty()),
            b"priority" => zone.priority = word.arg(0).and_then(Node::integer).unwrap_or(0).max(0) as u32,
            b"locked" => zone.locked = word.is_on(),
            b"connect_pads" => read_pad_joins(word, zone, notes),
            b"min_thickness" => zone.min_width = first_length(word).unwrap_or(zone.min_width),
            b"fill" => read_fill_settings(word, zone, notes),
            b"keepout" => zone.keepout = Some(read_keepout(word)),
            b"placement" => {
                zone.keepout.get_or_insert_default();
                notes.left_out(word);
            }
            b"polygon" => {
                let ring = word.get("pts").map(|pts| points(pts, notes)).unwrap_or_default();
                if !ring.is_empty() {
                    zone.outline.push(ring);
                }
            }
            b"filled_polygon" => self.zone_copper(word, zone, notes),
            b"uuid" | b"tstamp" => zone.uuid = uuid_number(&first_text(word)),
            b"attr" => zone.teardrop = word.get("teardrop").is_some(),
            // How the outline is hatched on screen, and words that are read together later.
            b"hatch" | b"property" | b"net_name" | b"filled_areas_thickness" | b"fill_segments" => {}
            _ => notes.unknown(word),
        }
    }

    /// A piece of the copper the file was last filled with.
    fn zone_copper(&self, node: Node<'a>, zone: &mut Zone, notes: &mut Notes<'a>) {
        let layer = match node.get("layer") {
            Some(layer) => self.layers.only_in(layer),
            None => zone.layers.iter().next(),
        };
        let Some(layer) = layer else {
            notes.problem("a zone's copper on a layer the board does not have", node);
            return;
        };
        zone.fills.push(ZoneFill {
            layer,
            outline: node.get("pts").map(|pts| points(pts, notes)).unwrap_or_default(),
            island: node.args().any(|word| word.word() == b"island" && word.is_on()),
        });
    }
}

/// A zone with what KiCad takes when the file does not say.
fn usual_zone(node: Node) -> Zone {
    Zone {
        name: None,
        net: NetId::NONE,
        layers: LayerSet::default(),
        outline: Vec::new(),
        fills: Vec::new(),
        priority: 0,
        clearance: MM / 2,
        min_width: MM / 4,
        join: PadJoin::Spokes,
        spoke_gap: MM / 2,
        spoke_width: MM / 2,
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: Some(node.id()),
    }
}

/// Before KiCad 6 items had a time instead, which is the end of the number.
fn uuid_number(text: &str) -> u128 {
    let digits: String = text.chars().filter(|&c| c != '-').collect();
    u128::from_str_radix(&digits, 16).unwrap_or(0)
}

fn read_pad_joins<'a>(node: Node<'a>, zone: &mut Zone, notes: &mut Notes<'a>) {
    for word in node.args() {
        match word.word() {
            b"yes" => zone.join = PadJoin::Solid,
            b"no" => zone.join = PadJoin::None,
            b"thru_hole_only" => zone.join = PadJoin::SpokesOnHoles,
            b"clearance" => zone.clearance = first_length(word).unwrap_or(zone.clearance),
            _ => notes.unknown(word),
        }
    }
}

fn read_fill_settings<'a>(node: Node<'a>, zone: &mut Zone, notes: &mut Notes<'a>) {
    for word in node.args() {
        match word.word() {
            b"yes" | b"no" | b"arc_segments" => {}
            b"thermal_gap" => zone.spoke_gap = first_length(word).unwrap_or(zone.spoke_gap),
            b"thermal_bridge_width" => zone.spoke_width = first_length(word).unwrap_or(zone.spoke_width),
            // Only `hatch_thickness` is known to be used, which is how every hatch is filled here.
            b"hatch_border_algorithm" if first_raw(word) != b"hatch_thickness" => notes.left_out(word),
            b"hatch_border_algorithm" => {}
            // Read together, as they belong to each other.
            b"mode"
            | b"hatch_thickness"
            | b"hatch_gap"
            | b"hatch_orientation"
            | b"hatch_smoothing_level"
            | b"hatch_smoothing_value"
            | b"hatch_min_hole_area"
            | b"smoothing"
            | b"radius"
            | b"island_removal_mode"
            | b"island_area_min" => {}
            _ => notes.unknown(word),
        }
    }
}

fn read_keepout(node: Node) -> Keepout {
    let forbids = |what| node.get(what).is_some_and(|word| word.has("not_allowed"));
    Keepout {
        tracks: forbids("tracks"),
        vias: forbids("vias"),
        pads: forbids("pads"),
        copper: forbids("copperpour"),
        footprints: forbids("footprints"),
    }
}
