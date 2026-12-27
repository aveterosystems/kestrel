//! What single pads, footprints and groups of a board file ask for themselves.
//!
//! The words are those of KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{DesignSettings, Exclusion, FootprintDetails, Nm, PadDetails, UnusedRings, Whose};

use super::accepted::Accepted;
use crate::board::hatch_offsets;
use crate::values::{first_length, first_text, pair, shared_text};
use crate::{LoadedBoard, Node};

pub(super) fn read(loaded: &LoadedBoard, settings: &mut DesignSettings, accepted: &[Accepted]) {
    let root = loaded.tree.root();
    let setup = root.get("setup");
    settings.mask_bridges_in_footprints = setup
        .and_then(|s| s.get("allow_soldermask_bridges_in_footprints"))
        .is_some_and(Node::is_on);
    let layer_of = |layer: Node| loaded.board.layer(&first_text(layer));
    let zones = setup.and_then(|s| s.get("zone_defaults"));
    settings.hatch_offsets = zones.map(|z| hatch_offsets(z, layer_of)).unwrap_or_default();
    root.args()
        .filter(|item| matches!(item.head(), b"footprint" | b"module"))
        .for_each(|part| footprint(part, settings));
    read_uuids(root, settings, accepted);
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
        let own = PadDetails {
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

fn unused_rings(pad: Node) -> UnusedRings {
    let is_on = |name: &str| pad.get(name).is_some_and(Node::is_on);
    match (is_on("remove_unused_layers"), is_on("keep_end_layers")) {
        (false, _) => UnusedRings::Keep,
        (true, false) => UnusedRings::Remove,
        (true, true) => UnusedRings::KeepEnds,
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

/// Finds the items that groups and accepted findings name by uuid.
fn read_uuids(root: Node, settings: &mut DesignSettings, accepted: &[Accepted]) {
    let groups: Vec<GroupNode> = root.args().filter_map(group).collect();
    let members = groups.iter().flat_map(|g| &g.members).map(|m| m.text().into_owned());
    let by_uuid = by_uuid(
        root,
        members.chain(accepted.iter().flat_map(|a| a.items.clone())).collect(),
    );
    settings.checks.exclusions = accepted.iter().map(|a| a.found(&by_uuid)).collect();
    settings.groups = group_names(&groups, &by_uuid);
    let tuned = groups.iter().filter(|g| g.is_tuning).flat_map(|g| &g.members);
    settings.tuned = tuned.filter_map(|m| by_uuid.get(&*m.text())?.src).collect();
}

/// The accepted findings with the numbers that their items have in a file.
pub(super) fn find_accepted(root: Node, accepted: &[Accepted]) -> Vec<Exclusion> {
    let by_uuid = by_uuid(root, accepted.iter().flat_map(|a| a.items.clone()).collect());
    accepted.iter().map(|a| a.found(&by_uuid)).collect()
}

/// Where the items with these uuids are. Most boards want none, and then nothing is searched.
fn by_uuid(root: Node, wanted: HashSet<String>) -> HashMap<String, Whose> {
    let mut found = HashMap::new();
    if wanted.is_empty() {
        return found;
    }
    for item in root.args() {
        find_uuid(item, None, &wanted, &mut found);
        if matches!(item.head(), b"footprint" | b"module") {
            item.args()
                .for_each(|inside| find_uuid(inside, Some(item.id()), &wanted, &mut found));
        }
    }
    found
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

fn find_uuid(item: Node, part: Option<u32>, wanted: &HashSet<String>, by_uuid: &mut HashMap<String, Whose>) {
    let uuid = item
        .args()
        .find(|c| matches!(c.head(), b"uuid" | b"tstamp" | b"id"))
        .and_then(|u| u.arg(0));
    if let Some(uuid) = uuid.map(|u| u.text()).filter(|u| wanted.contains(&**u)) {
        let src = Some(item.id());
        by_uuid.insert(uuid.into_owned(), Whose { sheet: 0, part, src });
    }
}

/// Every item's groups, from the one it is in to the outermost.
fn group_names(groups: &[GroupNode], by_uuid: &HashMap<String, Whose>) -> HashMap<u32, Vec<Arc<str>>> {
    let mut parent: HashMap<u32, &GroupNode> = HashMap::new();
    for group in groups {
        let members = group
            .members
            .iter()
            .filter_map(|m| by_uuid.get(&*m.text())?.src.as_ref());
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
            r#"(kicad_pcb
                (footprint "a" (attr smd allow_missing_courtyard)
                    (component_classes (class "Hot"))
                    (pad "1" smd rect (size 1 1) (die_length 0.3))
                    (pad "2" smd rect (size 1 1))))"#,
        );
        let footprint = s.footprints.values().next().unwrap();
        assert!(footprint.no_courtyard && !footprint.mask_bridges);
        assert_eq!(&*footprint.classes[0], "Hot");
        assert_eq!(s.pads.len(), 1);
        let pad = s.pads.values().next().unwrap();
        assert_eq!(pad.die_length, 300_000);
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
