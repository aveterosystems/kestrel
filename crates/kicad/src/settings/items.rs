//! What single pads, vias, footprints and groups of a board file ask for themselves.
//!
//! The words are those of KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{DesignSettings, FootprintDetails, Nm, PadDetails, PadUse, Tented, UnusedRings};

use super::Accepted;
use crate::board::hatch_offsets;
use crate::values::{first_length, first_text, pair, shared_text};
use crate::{LoadedBoard, Node};

pub(super) fn read(loaded: &LoadedBoard, settings: &mut DesignSettings, accepted: &[Accepted]) {
    let root = loaded.tree.root();
    let setup = root.get("setup");
    let usual = setup.and_then(|s| s.get("tenting"));
    settings.tented = usual.map_or(Tented::default(), |t| tented(t, Tented::default()));
    settings.mask_bridges_in_footprints = setup
        .and_then(|s| s.get("allow_soldermask_bridges_in_footprints"))
        .is_some_and(Node::is_on);
    let layer_of = |layer: Node| loaded.board.layer(&first_text(layer));
    let zones = setup.and_then(|s| s.get("zone_defaults"));
    settings.hatch_offsets = zones.map(|z| hatch_offsets(z, layer_of)).unwrap_or_default();
    for property in root.all("property") {
        if let (Some(name), Some(value)) = (property.arg(0), property.arg(1)) {
            settings.variables.insert(shared_text(name), shared_text(value));
        }
    }
    for item in root.args() {
        match item.head() {
            b"via" => {
                settings.has_machined_holes |= is_machined(item);
                if let Some(own) = item.get("tenting") {
                    let own = tented(own, settings.tented);
                    settings.vias.insert(item.id(), own);
                }
            }
            b"footprint" | b"module" => footprint(item, settings),
            _ => {}
        }
    }
    read_uuids(root, settings, accepted);
}

/// `(tenting (front yes) (back no))`, or `(tenting front)` in older files.
fn tented(node: Node, usual: Tented) -> Tented {
    let side = |name: &str, usual: bool| match node.get(name) {
        Some(side) => side.is_on(),
        None if node.args().any(|a| !a.is_list()) => node.has(name),
        None => usual,
    };
    Tented {
        top: side("front", usual.top),
        bottom: side("back", usual.bottom),
    }
}

pub(crate) fn footprint(node: Node, settings: &mut DesignSettings) {
    let mut own = FootprintDetails::default();
    if let Some(attributes) = node.get("attr") {
        own.no_courtyard = attributes.has("allow_missing_courtyard");
        own.mask_bridges = attributes.has("allow_soldermask_bridges");
    }
    if let Some(classes) = node.get("component_classes") {
        own.classes = classes.all("class").map(first_text).collect();
    }
    own.has_own_layers = node.get("stackup").is_some();
    if own != FootprintDetails::default() {
        settings.footprints.insert(node.id(), own);
    }
    for pad in node.all("pad") {
        settings.has_machined_holes |= is_machined(pad);
        let own = PadDetails {
            used_as: pad.get("property").map_or(PadUse::Plain, pad_use),
            pin_type: pad.get("pintype").map(first_text).unwrap_or_default(),
            die_length: pad.get("die_length").and_then(first_length).unwrap_or(0),
            unused_rings: unused_rings(pad),
            has_no_size: has_no_size(pad),
        };
        if own != PadDetails::default() {
            settings.pads.insert(pad.id(), own);
        }
    }
}

/// A pad with a shape of its own has the size of that shape.
fn has_no_size(pad: Node) -> bool {
    let is_custom = pad.arg(2).is_some_and(|shape| &*shape.text() == "custom");
    let is_whole = |(w, h): (Nm, Nm)| w > 0 && h > 0;
    let on_layers = pad.get("padstack").into_iter().flat_map(|stack| stack.all("layer"));
    let mut sizes = on_layers.filter_map(|layer| layer.get("size")).chain(pad.get("size"));
    !is_custom && (pad.get("size").is_none() || !sizes.all(|size| pair(size).is_some_and(is_whole)))
}

fn is_machined(hole: Node) -> bool {
    let words = [
        "backdrill",
        "tertiary_drill",
        "front_post_machining",
        "back_post_machining",
    ];
    words.iter().any(|word| hole.get(word).is_some())
}

fn unused_rings(pad: Node) -> UnusedRings {
    let is_on = |name: &str| pad.get(name).is_some_and(Node::is_on);
    match (is_on("remove_unused_layers"), is_on("keep_end_layers")) {
        (false, _) => UnusedRings::Keep,
        (true, false) => UnusedRings::Remove,
        (true, true) => UnusedRings::KeepEnds,
    }
}

fn pad_use(property: Node) -> PadUse {
    match property.arg(0).map_or(&b""[..], Node::raw) {
        b"pad_prop_bga" => PadUse::Bga,
        b"pad_prop_fiducial_glob" => PadUse::GlobalFiducial,
        b"pad_prop_fiducial_loc" => PadUse::LocalFiducial,
        b"pad_prop_testpoint" => PadUse::TestPoint,
        b"pad_prop_heatsink" => PadUse::Heatsink,
        b"pad_prop_castellated" => PadUse::Castellated,
        b"pad_prop_mechanical" => PadUse::Mechanical,
        b"pad_prop_pressfit" => PadUse::PressFit,
        _ => PadUse::Plain,
    }
}

/// A group, with the uuids of what is in it.
struct GroupNode<'a> {
    id: u32,
    name: Arc<str>,
    members: Vec<Node<'a>>,
    /// Made to give a track its length.
    is_tuning: bool,
}

/// Finds the items that groups and accepted findings name by uuid. Most boards have neither, and
/// then nothing is searched.
fn read_uuids(root: Node, settings: &mut DesignSettings, accepted: &[Accepted]) {
    let groups: Vec<GroupNode> = root.args().filter_map(group).collect();
    let members = groups.iter().flat_map(|g| &g.members).map(|m| m.text().into_owned());
    let wanted: HashSet<String> = members.chain(accepted.iter().flat_map(|a| a.items.clone())).collect();
    let mut by_uuid = HashMap::new();
    let search: Vec<Node> = if wanted.is_empty() {
        Vec::new()
    } else {
        root.args().collect()
    };
    for item in search {
        find_uuids(item, &wanted, &mut by_uuid);
        if matches!(item.head(), b"footprint" | b"module") {
            item.args().for_each(|part| find_uuids(part, &wanted, &mut by_uuid));
        }
    }
    settings.exclusions = accepted.iter().map(|a| a.found(&by_uuid)).collect();
    settings.groups = group_names(&groups, &by_uuid);
    let tuned = groups.iter().filter(|g| g.is_tuning).flat_map(|g| &g.members);
    settings.tuned = tuned.filter_map(|m| by_uuid.get(&*m.text()).copied()).collect();
}

fn group(node: Node) -> Option<GroupNode> {
    if !matches!(node.head(), b"group" | b"generated") {
        return None;
    }
    let name = node
        .arg(0)
        .filter(|n| !n.is_list())
        .or_else(|| node.get("name")?.arg(0));
    Some(GroupNode {
        id: node.id(),
        name: name.map(shared_text).unwrap_or_default(),
        members: node.get("members").into_iter().flat_map(Node::args).collect(),
        is_tuning: node
            .get("type")
            .and_then(|t| t.arg(0))
            .is_some_and(|t| &*t.text() == "tuning_pattern"),
    })
}

fn find_uuids(item: Node, wanted: &HashSet<String>, by_uuid: &mut HashMap<String, u32>) {
    let uuid = item
        .args()
        .find(|c| matches!(c.head(), b"uuid" | b"tstamp" | b"id"))
        .and_then(|u| u.arg(0));
    if let Some(uuid) = uuid.map(|u| u.text()).filter(|u| wanted.contains(&**u)) {
        by_uuid.insert(uuid.into_owned(), item.id());
    }
}

/// Every item's groups, from the one it is in to the outermost.
fn group_names(groups: &[GroupNode], by_uuid: &HashMap<String, u32>) -> HashMap<u32, Vec<Arc<str>>> {
    let mut parent: HashMap<u32, &GroupNode> = HashMap::new();
    for group in groups {
        let members = group.members.iter().filter_map(|m| by_uuid.get(&*m.text()));
        parent.extend(members.map(|&member| (member, group)));
    }
    let names = |&item: &u32| {
        let first = parent.get(&item).copied();
        // A damaged file may have groups inside each other, which this ends.
        let chain = std::iter::successors(first, |g| parent.get(&g.id).copied()).take(groups.len());
        (item, chain.map(|g| g.name.clone()).collect())
    };
    parent.keys().map(names).collect()
}

#[cfg(test)]
mod tests {
    use ecad_model::Board;

    use super::*;
    use crate::Tree;

    fn settings(board: &str) -> DesignSettings {
        let loaded = LoadedBoard {
            board: Board::default(),
            tree: Tree::parse(board.as_bytes().to_vec()).unwrap(),
            notes: Vec::new(),
        };
        let mut settings = DesignSettings::default();
        read(&loaded, &mut settings, &[]);
        settings
    }

    #[test]
    fn pads_and_footprints_keep_what_they_ask_for() {
        let s = settings(
            r#"(kicad_pcb (setup (tenting front))
                (footprint "a" (attr smd allow_missing_courtyard)
                    (component_classes (class "Hot"))
                    (pad "1" smd rect (size 1 1) (property pad_prop_heatsink) (pintype "free"))
                    (pad "2" smd rect (size 1 1)))
                (via (backdrill (size 0.5)) (tenting (front no))))"#,
        );
        assert!(s.has_machined_holes);
        let footprint = s.footprints.values().next().unwrap();
        assert!(footprint.no_courtyard && !footprint.mask_bridges);
        assert_eq!(&*footprint.classes[0], "Hot");
        assert_eq!(s.pads.len(), 1);
        let pad = s.pads.values().next().unwrap();
        assert_eq!(pad.used_as, PadUse::Heatsink);
        assert_eq!(&*pad.pin_type, "free");
        assert_eq!((s.tented.top, s.tented.bottom), (true, false));
        let via = s.vias.values().next().unwrap();
        assert_eq!((via.top, via.bottom), (false, false));
    }

    #[test]
    fn groups_inside_groups_are_followed_and_loops_end() {
        let s = settings(
            r#"(kicad_pcb (segment (uuid "s"))
                (group "inner" (uuid "i") (members "s"))
                (group "outer" (uuid "o") (members "i" "o")))"#,
        );
        let names = s
            .groups
            .values()
            .map(|names| names.iter().map(|n| &**n).collect::<Vec<_>>());
        let all: Vec<_> = names.collect();
        assert!(all.iter().any(|n| n.starts_with(&["inner", "outer"])), "{all:?}");
    }

    #[test]
    fn only_tuning_patterns_are_tuned() {
        let s = settings(
            r#"(kicad_pcb (segment (uuid "s")) (segment (uuid "t"))
                (generated (uuid "g") (type tuning_pattern) (members "s"))
                (generated (uuid "h") (type teardrop) (members "t")))"#,
        );
        assert_eq!(s.tuned.len(), 1);
    }
}
