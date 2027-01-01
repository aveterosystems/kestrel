//! Teardrops where tracks run out of pads and vias, made as KiCad makes them: areas of copper that are marked as
//! teardrops, with the settings that asked for them kept on each pad and via.
//!
//! - `anchors`: the pads and vias, their copper, the tracks that run out of them and their teardrops
//! - `shape`: the outline of one teardrop
//! - `outline`: convex rings, as pads and vias are turned into for that
//! - `renew`: teardrops kept up with the copper they are on
//!
//! Which ones get teardrops and their priorities follow `TEARDROP_MANAGER` in KiCad's `pcbnew/teardrop/teardrop.cpp`.
//! Copyright (C) 2021 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod anchors;
mod outline;
mod renew;
mod shape;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use ecad_edit::{Anchor, Command, Item, New};
use ecad_model::{Board, Islands, LayerId, MM, NetId, PadJoin, Point, Pour, Teardrop, TeardropSetup, Zone, ZoneFill};

use anchors::{Kind, Spot, is_wanted, meetings, spots, target, teardrops_of, tracks_by_net};
pub(crate) use outline::{circle, contains, cross, encloses, from_leg, is_off_rim, pad_ring};
pub use renew::renew_teardrops;
pub(crate) use renew::teardrops_on;

/// What adding or removing teardrops comes to, as one step.
#[derive(Clone, Debug)]
pub struct Teardrops {
    pub command: Command,
    /// How many pads and vias it was for.
    pub spots: usize,
    pub added: usize,
    pub removed: usize,
}

/// KiCad's `MAGIC_TEARDROP_ZONE_ID`: teardrops have priorities from here up on each layer.
const FIRST_PRIORITY: u32 = 30_000;

/// Teardrops for the pads and vias that are chosen, or all of them, of the kinds the board setup asks for, in the
/// shapes it gives. Those they had are made anew. `chosen` may hold vias, parts for their pads, tracks for what
/// they run out of, and teardrops for what they are on.
pub fn add_teardrops(board: &Board, chosen: Option<&[Item]>, setup: &TeardropSetup) -> Teardrops {
    let mut set = Vec::new();
    let mut wanted: Vec<Spot> = Vec::new();
    for mut spot in in_scope(board, chosen).into_iter().filter(|s| fits(s, setup)) {
        let first = spot.layers.iter().next().unwrap_or_default();
        let shape = if spot.is_round(first) { setup.round } else { setup.rect };
        let teardrop = Teardrop { enabled: true, ..shape };
        if spot.teardrop != teardrop {
            set.push((spot.anchor, teardrop));
        }
        spot.teardrop = teardrop;
        wanted.push(spot);
    }
    let remove = old_teardrops(board, &wanted, false);
    let add = new_teardrops(board, &wanted, &remove);
    finish(set, remove, add, wanted.len(), true)
}

/// No teardrops for the pads and vias that are chosen, or for any. They keep their shapes for another time.
pub fn remove_teardrops(board: &Board, chosen: Option<&[Item]>) -> Teardrops {
    let spots = in_scope(board, chosen);
    let set = spots
        .iter()
        .filter(|s| s.teardrop.enabled)
        .map(|s| {
            let off = Teardrop {
                enabled: false,
                ..s.teardrop
            };
            (s.anchor, off)
        })
        .collect();
    let remove = old_teardrops(board, &spots, chosen.is_none());
    finish(set, remove, Vec::new(), spots.len(), false)
}

fn finish(set: Vec<(Anchor, Teardrop)>, remove: Vec<Item>, add: Vec<New>, spots: usize, adding: bool) -> Teardrops {
    let (added, removed) = (add.len(), remove.len());
    Teardrops {
        command: Command::Teardrops {
            set,
            remove,
            add,
            adding,
        },
        spots,
        added,
        removed,
    }
}

/// The pads and vias that are chosen, or all of them.
fn in_scope(board: &Board, chosen: Option<&[Item]>) -> Vec<Spot> {
    let all = spots(board);
    let Some(chosen) = chosen else { return all };
    let chosen: HashSet<Item> = chosen.iter().copied().collect();
    let mut by_net = tracks_by_net(board);
    let is_chosen_track = |n: &usize| u32::try_from(*n).is_ok_and(|n| chosen.contains(&Item::Track(n)));
    by_net.values_mut().for_each(|tracks| tracks.retain(is_chosen_track));
    let has_chosen_teardrop = |spot: &Spot| {
        let any_zone = chosen.iter().any(|i| matches!(i, Item::Zone(_)));
        any_zone
            && teardrops_of(board, spot)
                .into_iter()
                .any(|z| chosen.contains(&Item::Zone(z)))
    };
    let is_chosen = |spot: &Spot| match spot.anchor {
        Anchor::Via(n) => chosen.contains(&Item::Via(n)) || has_chosen_teardrop(spot),
        Anchor::Pad(f, _) => chosen.contains(&Item::Footprint(f)) || has_chosen_teardrop(spot),
    };
    let is_met = |spot: &Spot| !meetings(board, &by_net, spot).is_empty();
    all.into_iter().filter(|s| is_chosen(s) || is_met(s)).collect()
}

/// Whether the board setup asks for teardrops on this kind of pad or via.
fn fits(spot: &Spot, setup: &TeardropSetup) -> bool {
    let first = spot.layers.iter().next().unwrap_or_default();
    match spot.kind {
        Kind::Via => setup.vias,
        _ if setup.round_only && !spot.is_round(first) => false,
        Kind::ThroughPad => setup.through_pads,
        Kind::SurfacePad => setup.surface_pads,
    }
}

/// The teardrops on these pads and vias, or every one on the board.
fn old_teardrops(board: &Board, spots: &[Spot], every: bool) -> Vec<Item> {
    let numbers: BTreeSet<u32> = if every {
        let all = board.zones.iter().enumerate().filter(|(_, z)| z.teardrop);
        all.map(|(n, _)| n as u32).collect()
    } else {
        spots.iter().flat_map(|s| teardrops_of(board, s)).collect()
    };
    numbers.into_iter().map(Item::Zone).collect()
}

/// A teardrop for every track that runs out of these pads and vias, with priorities that the teardrops that stay
/// do not have.
fn new_teardrops(board: &Board, spots: &[Spot], removed: &[Item]) -> Vec<New> {
    let by_net = tracks_by_net(board);
    let mut made: Vec<(LayerId, f64, Zone)> = Vec::new();
    for spot in spots {
        for (_, meeting) in meetings(board, &by_net, spot) {
            if !is_wanted(board, spot, &meeting, &spot.teardrop) {
                continue;
            }
            let Some(ring) = spot.ring(meeting.layer) else { continue };
            let Some(corners) = shape::teardrop(&spot.teardrop, meeting.entry, &target(spot, meeting.layer, &ring))
            else {
                continue;
            };
            made.push((
                meeting.layer,
                outline::area(&corners),
                zone(spot.net, meeting.layer, corners),
            ));
        }
    }
    // As `setTeardropPriorities`: by layer, the largest first.
    made.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let mut taken: BTreeMap<LayerId, BTreeSet<u32>> = BTreeMap::new();
    for (n, z) in board.zones.iter().enumerate() {
        if z.teardrop && !removed.contains(&Item::Zone(n as u32)) {
            for layer in z.layers.iter() {
                taken.entry(layer).or_default().insert(z.priority);
            }
        }
    }
    let mut next: BTreeMap<LayerId, u32> = BTreeMap::new();
    made.into_iter()
        .map(|(layer, _, mut zone)| {
            let taken = taken.entry(layer).or_default();
            let priority = next.entry(layer).or_insert(FIRST_PRIORITY);
            while taken.contains(priority) {
                *priority += 1;
            }
            zone.priority = *priority;
            *priority += 1;
            New::Zone(Arc::new(zone))
        })
        .collect()
}

/// An area as `TEARDROP_MANAGER::createTeardrop` makes one, filled as its outline until the areas are filled again.
fn zone(net: NetId, layer: LayerId, corners: Vec<Point>) -> Zone {
    Zone {
        name: None,
        net,
        layers: [layer].into_iter().collect(),
        outline: vec![corners.clone()],
        fills: vec![ZoneFill {
            layer,
            outline: corners,
            island: false,
        }],
        priority: FIRST_PRIORITY,
        clearance: 0,
        min_width: 25_400,
        join: PadJoin::Solid,
        spoke_gap: MM / 2,
        spoke_width: MM / 2,
        pour: Pour {
            islands: Islands::Keep,
            ..Pour::default()
        },
        keepout: None,
        teardrop: true,
        locked: false,
        uuid: 0,
        src: None,
    }
}
