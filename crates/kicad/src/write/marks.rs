//! What the model keeps by an item's number: what is locked and which texts turn freely, as its types have no field for
//! it, the groups, and which texts are markings.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

use super::groups::{is_group, members, name};
use super::uuid::uuid_number;
use crate::values::shared_text;
use crate::{Node, Tree};

/// Finds the drawings and texts that are locked, the texts of parts that need not stay readable, and the groups.
pub(crate) fn read_marks(tree: &Tree, board: &mut Board) {
    let node = |src: Source| tree.node(src?);
    let drawn = board
        .shapes
        .iter()
        .map(|s| s.src)
        .chain(board.texts.iter().map(|t| t.src));
    let on_parts = |f: &Footprint| {
        let texts = f
            .properties
            .iter()
            .filter_map(|p| p.text.as_ref())
            .chain(&f.texts)
            .chain(&f.private.texts);
        texts.map(|t| t.src).collect::<Vec<_>>()
    };
    let part_texts: Vec<Source> = board.footprints.iter().flat_map(|f| on_parts(f)).collect();
    let is_locked = |src: &u32| node(Some(*src)).is_some_and(says_locked);
    let is_free = |src: &u32| {
        let n = node(Some(*src));
        // Only plain texts are kept readable, and not those of text boxes, tables and dimensions.
        if n.is_some_and(|n| !matches!(n.head(), b"fp_text" | b"property")) {
            return true;
        }
        // Files from before KiCad 8 have the word behind the angle.
        let old = n.and_then(|n| n.get("at")).is_some_and(|at| at.has("unlocked"));
        old || n.is_some_and(|n| n.args().any(|w| w.word() == b"unlocked" && w.is_on()))
    };
    board.locked = Arc::new(
        drawn
            .chain(part_texts.iter().copied())
            .flatten()
            .filter(is_locked)
            .collect(),
    );
    board.free_texts = Arc::new(part_texts.iter().copied().flatten().filter(is_free).collect());
    let marking = |src: u32| {
        let uuid = uuid_number(&name(node(Some(src))?)?);
        is_marking(uuid).then_some((src, uuid))
    };
    board.markings = Arc::new(board.texts.iter().filter_map(|t| marking(t.src?)).collect());
    board.groups = Arc::new(read_groups(tree, board));
}

fn says_locked(node: Node) -> bool {
    node.args().any(|w| w.word() == b"locked" && w.is_on())
}

/// The groups, with what the file calls their members looked up. Names that nothing has are left out.
fn read_groups(tree: &Tree, board: &Board) -> Vec<Group> {
    let nodes: Vec<Node> = tree.root().args().filter(is_group).collect();
    let wanted: HashSet<String> = nodes
        .iter()
        .flat_map(|&g| members(g))
        .map(|m| m.text().into())
        .collect();
    if nodes.is_empty() {
        return Vec::new();
    }
    let mut numbers: HashMap<String, u32> = HashMap::new();
    for item in tree.root().args().filter(|n| n.is_list()) {
        if let Some(name) = name(item).filter(|n| wanted.contains(n)) {
            numbers.entry(name).or_insert(item.id());
        }
    }
    let known: HashSet<u32> = board.numbers().chain(nodes.iter().map(|n| n.id())).collect();
    let group = |&node: &Node| {
        // Old files say that it is locked with a word, on either side of its name.
        let title = node.args().find(|n| !n.is_list() && n.raw() != b"locked");
        let all: Vec<u32> = members(node).filter_map(|m| numbers.get(&*m.text()).copied()).collect();
        let held: Vec<u32> = all.iter().copied().filter(|n| known.contains(n)).collect();
        Group {
            name: title
                .or_else(|| node.get("name")?.arg(0))
                .map(shared_text)
                .unwrap_or_default(),
            has_more: held.len() < all.len(),
            members: held,
            locked: says_locked(node),
            src: Some(node.id()),
            generated: None,
        }
    };
    nodes.iter().map(group).collect()
}
