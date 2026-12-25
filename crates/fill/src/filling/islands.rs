//! Copper that no pad of its net reaches.
//!
//! What counts as an island, and which are removed, is ported from `ZONE_FILLER::Fill` in KiCad's
//! `pcbnew/zone_filler.cpp` and `CN_VISITOR` in `pcbnew/connectivity/connectivity_algo.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::{LayerId, NetId, Rect};
use rayon::prelude::*;

use super::wiring::Wiring;
use super::{Island, PartId};
use crate::areas::Areas;
use crate::region::{Locator, Region, ring_area};
use ecad_model::Islands;
use ecad_rules::ItemId;

pub(super) type Pieces = HashMap<PartId, Arc<Vec<Island>>>;

/// The pieces a region is made of, none of them known to be an island.
pub(super) fn pieces_of(copper: &Region) -> Vec<Island> {
    let pieces = copper.pieces().into_iter();
    pieces.map(|piece| Island { piece, alone: false }).collect()
}

pub(super) fn region_of(pieces: &[Island]) -> Region {
    Region {
        rings: pieces.iter().flat_map(|i| i.piece.rings.iter().cloned()).collect(),
    }
}

/// Finds the islands among `pieces`, and removes those that their area does not want, but only
/// from areas that `may_change`. Gives back the areas that lost some.
pub(super) fn remove_islands(
    pieces: &mut Pieces,
    areas: &Areas,
    wirings: &HashMap<NetId, Wiring>,
    may_change: &(dyn Fn(ItemId) -> bool + Sync),
) -> Vec<ItemId> {
    let mut nets = parts_by_net(pieces, areas);
    nets.retain(|(_, parts)| parts.iter().any(|part| may_change(part.0)));
    let found: Vec<(PartId, Vec<bool>)> = nets
        .par_iter()
        .flat_map(|(net, parts)| alone(parts, pieces, wirings.get(net)))
        .collect();
    let mut by_area: BTreeMap<ItemId, Vec<(LayerId, Vec<bool>)>> = BTreeMap::new();
    for ((area, layer), alone) in found.into_iter().filter(|(part, _)| may_change(part.0)) {
        by_area.entry(area).or_default().push((layer, alone));
    }
    let mut removed = Vec::new();
    for area in areas.list.iter().filter(|a| by_area.contains_key(&a.id)) {
        let layers = &by_area[&area.id];
        // An area with nothing to hold on to at all keeps everything.
        let nothing_joined = layers.iter().flat_map(|(_, alone)| alone).all(|&alone| alone);
        let wanted = if nothing_joined {
            Islands::Keep
        } else {
            area.zone.pour.islands
        };
        for (layer, alone) in layers {
            let part = pieces.entry((area.id, *layer)).or_default();
            if alone.contains(&true) && drop_unwanted(Arc::make_mut(part), alone, wanted) {
                removed.push(area.id);
            }
        }
    }
    removed.dedup();
    removed
}

fn parts_by_net(pieces: &Pieces, areas: &Areas) -> Vec<(NetId, Vec<PartId>)> {
    let mut nets: BTreeMap<NetId, Vec<PartId>> = BTreeMap::new();
    for area in &areas.list {
        let layers = area.zone.layers.iter().map(|l| (area.id, l));
        let parts = layers.filter(|part| pieces.contains_key(part));
        nets.entry(area.zone.net).or_default().extend(parts);
    }
    nets.into_iter().collect()
}

/// Whether any was removed.
fn drop_unwanted(pieces: &mut Vec<Island>, alone: &[bool], wanted: Islands) -> bool {
    let before = pieces.len();
    let mut alone = alone.iter();
    pieces.retain_mut(|island| {
        island.alone = alone.next().copied().unwrap_or(false);
        let area = || island.piece.rings.iter().map(|r| ring_area(r)).sum::<f64>();
        !island.alone
            || match wanted {
                Islands::Remove => false,
                Islands::Keep => true,
                Islands::RemoveBelow(least) => area() >= least,
            }
    });
    pieces.len() != before
}

/// For each piece of a net, whether no pad reaches it.
fn alone(parts: &[PartId], pieces: &Pieces, wiring: Option<&Wiring>) -> Vec<(PartId, Vec<bool>)> {
    let nothing = Wiring::default();
    let wiring = wiring.unwrap_or(&nothing);
    let mut groups = wiring.groups.clone();
    let mut nodes: Vec<(LayerId, Rect, &Island, Locator)> = Vec::new();
    for part in parts {
        for island in pieces[part].iter() {
            nodes.push((part.1, island.piece.bounds(), island, Locator::new(&island.piece.rings)));
        }
    }
    let first = wiring.wires.len();
    for (n, (layer, bounds, _, copper)) in nodes.iter().enumerate() {
        let node = groups.add();
        for wire in wiring.near(bounds) {
            let wire_there = &wiring.wires[wire];
            let may_join = wire_there.layers.contains(*layer) && !wire_there.is_milled;
            if may_join && groups.of(wire) != groups.of(node) && copper.meets(&wire_there.rings) {
                groups.join(wire, node);
            }
        }
        for (m, (other_layer, other_bounds, _, other)) in nodes[..n].iter().enumerate() {
            let near = other_layer == layer && other_bounds.intersects(bounds);
            if near && groups.of(first + m) != groups.of(node) && other.meets(&nodes[n].2.piece.rings) {
                groups.join(first + m, node);
            }
        }
    }
    let pads = wiring.wires.iter().enumerate().filter(|(_, w)| w.is_pad);
    let reached: std::collections::HashSet<usize> = pads.map(|(n, _)| groups.of(n)).collect();
    let mut next = first;
    let mut marks = Vec::new();
    for part in parts {
        let count = pieces[part].len();
        let alone = (next..next + count).map(|n| !reached.contains(&groups.of(n)));
        marks.push((*part, alone.collect()));
        next += count;
    }
    marks
}
