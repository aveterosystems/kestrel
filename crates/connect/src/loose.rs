//! Tracks and vias that lead nowhere.
//!
//! Ported from `CONNECTIVITY_DATA::TestTrackEndpointDangling` in KiCad's
//! `pcbnew/connectivity/connectivity_data.cpp`.
//! Copyright (C) 2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{NetId, Point};

use crate::item::{Item, ItemId, Slot};
use crate::items::Items;

/// Where a track has an end that nothing meets, or a via that joins fewer than two layers.
pub(crate) fn loose_end(items: &Items, slot: Slot) -> Option<Point> {
    let item = &items[slot];
    match (item.id, &item.anchors[..]) {
        (ItemId::Track(_), &[start, end]) => loose_track(items, slot, item, [start, end], true),
        (ItemId::Via(_), &[at]) => {
            let mut layers = items.joined(slot).map(|(_, other)| other.first_layer());
            let Some(first) = layers.next() else {
                return (item.carried != NetId::NONE).then_some(at);
            };
            layers.all(|layer| layer == first).then_some(at)
        }
        _ => None,
    }
}

/// Where a track has an end that nothing meets, where a short track wholly within a pad or via counts as loose too, as
/// KiCad's cleaner asks with `aIgnoreTracksInPads` off.
pub(crate) fn dangling_end(items: &Items, slot: Slot) -> Option<Point> {
    let item = &items[slot];
    match (item.id, &item.anchors[..]) {
        (ItemId::Track(_), &[start, end]) => loose_track(items, slot, item, [start, end], false),
        _ => None,
    }
}

fn loose_track(items: &Items, slot: Slot, track: &Item, ends: [Point; 2], in_pads: bool) -> Option<Point> {
    let mut met = [false; 2];
    for (_, other) in items.joined(slot) {
        let hits = ends.map(|end| other.covers(end, track.half_width(), track.layers));
        if hits != [true; 2] {
            met = [met[0] || hits[0], met[1] || hits[1]];
            continue;
        }
        // A short track within a zone is spare, but not loose, and so is one within a pad or via unless asked.
        if other.is_fill() || (in_pads && (other.is_pad() || matches!(other.id, ItemId::Via(_)))) {
            return None;
        }
        // Another track that covers both ends only counts for the nearer one.
        let apart = |end: Point| other.anchors.iter().map(|a| a.distance(end)).fold(f64::MAX, f64::min);
        met[usize::from(apart(ends[0]) >= apart(ends[1]))] = true;
    }
    match met {
        [true, true] => None,
        [false, _] => Some(ends[0]),
        _ => Some(ends[1]),
    }
}
