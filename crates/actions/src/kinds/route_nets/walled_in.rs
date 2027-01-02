//! Pairs that wall in a pad between their two halves, such as the ground pin in the middle of a protector. Nothing can
//! lead to it then, however the other nets go, so those two nets are laid one by one.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{Board, NetId};
use ecad_route::{ManyOptions, Watch, World, shut_in};
use ecad_rules::ItemId;

use super::pairs::LaidPairs;

/// The pairs to lay as single nets, each with the pad that it walls in.
pub(super) fn walling(
    before: &World,
    pairs: &LaidPairs,
    options: &ManyOptions,
    watch: Watch,
) -> Vec<([NetId; 2], ItemId)> {
    let board = before.board();
    let options = ManyOptions {
        nets: nets_beside(board, pairs, &options.nets),
        layers: options.layers.clone(),
        ..ManyOptions::default()
    };
    if options.nets.is_empty() {
        return Vec::new();
    }
    let shut = |world: &World| shut_in(world, &options, watch).unwrap_or_default();
    let after = shut(&pairs.world);
    if after.is_empty() {
        return Vec::new();
    }
    let was_shut: BTreeSet<ItemId> = shut(before).into_iter().map(|shut| shut.pad).collect();
    let mut found: Vec<([NetId; 2], ItemId)> = Vec::new();
    for shut in after.iter().filter(|shut| !was_shut.contains(&shut.pad)) {
        let round: Vec<NetId> = shut
            .by
            .iter()
            .filter_map(|&item| net_of(pairs.world.board(), item))
            .collect();
        for nets in pairs.side_by_side() {
            let is_round = nets.iter().any(|net| round.contains(net));
            if is_round && found.iter().all(|(other, _)| *other != nets) {
                found.push((nets, shut.pad));
            }
        }
    }
    found
}

/// The other nets of the parts that the pairs come to.
fn nets_beside(board: &Board, pairs: &LaidPairs, among: &[NetId]) -> Vec<NetId> {
    let halves: BTreeSet<NetId> = pairs.side_by_side().flatten().collect();
    let parts = board.footprints.iter().map(Arc::as_ref);
    let beside = parts.filter(|part| part.pads.iter().any(|pad| halves.contains(&pad.net)));
    let nets: BTreeSet<NetId> = beside.flat_map(|part| part.pads.iter().map(|pad| pad.net)).collect();
    let is_asked = |net: &NetId| among.is_empty() || among.contains(net);
    let others = nets.difference(&halves).copied();
    others.filter(|net| *net != NetId(0) && is_asked(net)).collect()
}

fn net_of(board: &Board, item: ItemId) -> Option<NetId> {
    match item {
        ItemId::Track(n) => Some(board.tracks.get(n as usize)?.net),
        ItemId::Via(n) => Some(board.vias.get(n as usize)?.net),
        ItemId::Pad(part, pad) => Some(board.footprints.get(part as usize)?.pads.get(pad as usize)?.net),
        _ => None,
    }
}
