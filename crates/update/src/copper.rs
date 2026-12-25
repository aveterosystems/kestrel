//! Tracks, vias and areas that go to another net with their pads.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ecad_check::parity::{Change, Difference, renamed_nets};
use ecad_connect::{Connectivity, ItemId};
use ecad_edit::Item;
use ecad_model::{Board, NetId};

use crate::nets::NetNumbers;

/// What goes where, once the pads in `moved`, each a part and a place in it, are on their new nets.
pub(crate) fn follow(
    board: &Board,
    accepted: &[Difference],
    moved: &HashMap<(usize, usize), NetId>,
    nets: &mut NetNumbers,
) -> Vec<(Item, NetId)> {
    if moved.is_empty() {
        return vec![];
    }
    let mut renamed = HashMap::new();
    for name in renamed_nets(board, accepted) {
        if let Some(from) = board.net(&name.from) {
            renamed.insert(from, nets.number(&name.to, board));
        }
    }
    let mut all: BTreeMap<Item, NetId> = whole_nets(board, &renamed);
    let old = |&(part, pad): &(usize, usize)| Some(board.footprints.get(part)?.pads.get(pad)?.net);
    let split: BTreeSet<NetId> = moved.keys().filter_map(old).collect();
    let split = split.iter().filter(|n| **n != NetId::NONE && !renamed.contains_key(n));
    let gone: HashSet<usize> = accepted
        .iter()
        .filter(|d| is_removal(d))
        .filter_map(|d| d.footprint)
        .collect();
    let mut joined = None;
    for &net in split {
        let joined = joined.get_or_insert_with(|| Connectivity::new(board));
        for cluster in joined.clusters(net) {
            if let Some(to) = destination(&cluster, moved, &gone) {
                all.extend(cluster.iter().filter_map(|&id| Some((line(id, board)?, to))));
            }
        }
    }
    all.into_iter().collect()
}

fn is_removal(difference: &Difference) -> bool {
    matches!(difference.change, Change::Remove | Change::RemoveRepeated(_))
}

/// Everything on nets all of whose pads go to one other net.
fn whole_nets(board: &Board, renamed: &HashMap<NetId, NetId>) -> BTreeMap<Item, NetId> {
    let to = |(item, net): (Item, NetId)| Some((item, *renamed.get(&net)?));
    let tracks = (0..).map(Item::Track).zip(board.tracks.iter().map(|t| t.net));
    let vias = (0..).map(Item::Via).zip(board.vias.iter().map(|v| v.net));
    let zones = (0..).map(Item::Zone).zip(board.zones.iter().map(|z| z.net));
    let shapes = (0..).map(Item::Shape).zip(board.shapes.iter().map(|s| s.net));
    tracks.chain(vias).chain(zones).chain(shapes).filter_map(to).collect()
}

/// The one net that all pads on a piece of copper go to.
fn destination(cluster: &[ItemId], moved: &HashMap<(usize, usize), NetId>, gone: &HashSet<usize>) -> Option<NetId> {
    let mut nets = cluster.iter().filter_map(|id| match *id {
        ItemId::Pad { footprint, pad } if !gone.contains(&footprint) => Some(moved.get(&(footprint, pad))),
        _ => None,
    });
    let first = *nets.next()??;
    (first != NetId::NONE && nets.all(|net| net == Some(&first))).then_some(first)
}

/// A line that can follow alone. An area belongs to its whole net, and a free via keeps its own.
fn line(id: ItemId, board: &Board) -> Option<Item> {
    match id {
        ItemId::Track(n) => Some(Item::Track(n as u32)),
        ItemId::Via(n) => (!board.vias[n].free).then_some(Item::Via(n as u32)),
        ItemId::Shape(n) => Some(Item::Shape(n as u32)),
        ItemId::Pad { .. } | ItemId::Drawn { .. } | ItemId::Fill { .. } => None,
    }
}
