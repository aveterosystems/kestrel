//! Which net each piece of copper counts as.
//!
//! Tracks, vias and drawn copper take the net of the pad they lead to, unless a via is marked as free.
//! Zones pass nothing on, except to a via that touches nothing else.
//!
//! Ported from `CN_CONNECTIVITY_ALGO::propagateConnections` and `searchConnections` in KiCad's
//! `pcbnew/connectivity/connectivity_algo.cpp` and `CN_CLUSTER::Add` in `connectivity_items.cpp`.
//! Copyright (C) 2016-2018 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::NetId;

use crate::item::{ItemId, Slot};
use crate::items::Items;

/// Works out the net of everything that leads to `changed` without going through a zone. Gives the
/// items whose net is now another, with the one they had.
pub(crate) fn settle(items: &mut Items, changed: &[Slot]) -> Vec<(Slot, NetId)> {
    let mut seen = vec![false; items.len()];
    let mut turned = Vec::new();
    for &start in changed {
        if seen[start as usize] || items[start].is_fill() {
            continue;
        }
        let group = without_zones(items, start, &mut seen);
        let shared = shared_net(items, &group);
        for slot in group {
            let net = shared.filter(|_| !items[slot].is_fixed());
            let net = net.unwrap_or_else(|| own_net(items, slot));
            let before = std::mem::replace(&mut items[slot].carried, net);
            if before != net {
                turned.push((slot, before));
            }
        }
    }
    turned
}

fn without_zones(items: &Items, start: Slot, seen: &mut [bool]) -> Vec<Slot> {
    seen[start as usize] = true;
    let mut group = vec![start];
    let mut next = 0;
    while let Some(&slot) = group.get(next) {
        next += 1;
        for (other, item) in items.joined(slot) {
            if !item.is_fill() && !std::mem::replace(&mut seen[other as usize], true) {
                group.push(other);
            }
        }
    }
    group
}

/// The net of the pads, or without pads that of the first item that has one. `None` when pads
/// disagree, as nobody but the user knows which is right.
fn shared_net(items: &Items, group: &[Slot]) -> Option<NetId> {
    let mut of_pads = None;
    let mut first: Option<(ItemId, NetId)> = None;
    for &slot in group {
        let item = &items[slot];
        let net = own_net(items, slot);
        if net == NetId::NONE {
            continue;
        }
        if item.is_pad() && !item.is_free && of_pads.replace(net).is_some_and(|other| other != net) {
            return None;
        }
        if first.is_none_or(|(id, _)| item.id < id) {
            first = Some((item.id, net));
        }
    }
    of_pads.or(first.map(|(_, net)| net))
}

/// The net it has on the board, or for a via that touches zones alone, the net of one of those.
fn own_net(items: &Items, slot: Slot) -> NetId {
    let item = &items[slot];
    if item.is_free || !matches!(item.id, ItemId::Via(_)) || !items.joined(slot).all(|(_, other)| other.is_fill()) {
        return item.net;
    }
    let zones: Vec<NetId> = items.joined(slot).map(|(_, zone)| zone.net).collect();
    if zones.contains(&item.net) {
        return item.net;
    }
    zones.into_iter().min().unwrap_or(item.net)
}
