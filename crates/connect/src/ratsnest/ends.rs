//! Where the lines of the ratsnest end on filled zones.
//!
//! Anchors of a cluster can be far from the zone that is part of it. A line that starts at a loose
//! pad then ends on the zone's edge instead, and a line between two zones where they come close.
//!
//! Ported from `RN_NET::OptimizeRNEdges` in KiCad's `pcbnew/ratsnest/ratsnest_data.cpp`.
//! Copyright (C) 2013-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;

use super::Link;
use crate::item::{Item, Slot};
use crate::items::Items;

pub(super) fn settle(items: &Items, link: &mut Link) {
    if is_loose(items, link.from) {
        if let Some(end) = nearest_zone(items, link.from, link.to) {
            link.to = end;
        }
    } else if is_loose(items, link.to) {
        if let Some(end) = nearest_zone(items, link.to, link.from) {
            link.from = end;
        }
    } else {
        between_zones(items, link);
    }
}

/// Whether nothing is joined to the item at that place.
fn is_loose(items: &Items, (slot, at): (Slot, Point)) -> bool {
    let layers = items[slot].layers;
    !items.connected(slot).any(|(_, other)| other.covers(at, 0.0, layers))
}

/// The item itself if it is a zone's, and the zones it is joined to, in the order of the board.
fn zones(items: &Items, slot: Slot) -> Vec<(Slot, &Item)> {
    let own = std::iter::once((slot, &items[slot]));
    let mut zones: Vec<_> = own.chain(items.connected(slot)).filter(|z| z.1.is_fill()).collect();
    zones.sort_unstable_by_key(|(_, zone)| zone.id);
    zones
}

/// The place on a zone at the far end that is nearer to `from` than the anchor there is.
fn nearest_zone(items: &Items, from: (Slot, Point), to: (Slot, Point)) -> Option<(Slot, Point)> {
    let layers = items[from.0].layers;
    zones(items, to.0)
        .into_iter()
        .filter(|(_, zone)| zone.layers.0 & layers.0 != 0)
        .filter_map(|(slot, zone)| Some((slot, zone.pour()?.nearest(from.1))))
        .map(|end| (from.1.distance(end.1), end))
        .filter(|&(length, _)| length < from.1.distance(to.1))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, end)| end)
}

// shortcut: goes back and forth between the two outlines until it settles, which can stop short of
// the very nearest places. Compare every pair of edges if lines are ever seen to start oddly.
fn between_zones(items: &Items, link: &mut Link) {
    let mut best = link.from.1.distance(link.to.1);
    let start = link.from.1;
    let (starts, ends) = (zones(items, link.from.0), zones(items, link.to.0));
    for (a, from) in starts {
        for &(b, to) in &ends {
            let (Some(from), Some(to)) = (from.pour(), to.pour()) else {
                continue;
            };
            let mut ends = (from.nearest(start), to.nearest(start));
            for _ in 0..8 {
                ends.0 = from.nearest(ends.1);
                ends.1 = to.nearest(ends.0);
            }
            let length = ends.0.distance(ends.1);
            if length < best {
                best = length;
                link.from = (a, ends.0);
                link.to = (b, ends.1);
            }
        }
    }
}
