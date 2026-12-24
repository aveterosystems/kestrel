//! Whether two footprints have the same areas.
//!
//! shortcut: how an area is filled, such as its hatch and its islands, is not compared, compare it once the
//! model has it.

use ecad_model::{Footprint, LayerSet, Point, Zone};

use super::alike::Leeway;
use super::pairs::{is_same_outline, pair_up};

pub(super) fn are_alike(own: &Footprint, library: &Footprint, inner: LayerSet) -> bool {
    pair_up(&own.zones, &library.zones, |a, b| {
        let settings = |zone: &Zone| {
            let spokes = (zone.join, zone.spoke_gap, zone.spoke_width);
            (zone.priority, zone.keepout, zone.clearance, zone.min_width, spokes)
        };
        // An area on inner layers is on all of them once it is on a board.
        let is_on_inner = inner.iter().next().is_some_and(|first| b.layers.contains(first));
        let leeway = Leeway {
            may_have: if is_on_inner { inner } else { LayerSet::default() },
            ..Leeway::default()
        };
        a.name == b.name
            && settings(a) == settings(b)
            && leeway.covers(a.layers, b.layers)
            && a.outline.len() == b.outline.len()
            && rings(own, a)
                .zip(rings(library, b))
                .all(|(a, b)| is_same_outline(&a, &b))
    })
}

/// The outline of an area within its footprint. The file has it as it is on the board.
fn rings(footprint: &Footprint, zone: &Zone) -> impl Iterator<Item = Vec<Point>> {
    let place = footprint.place;
    let inside = move |p: &Point| (*p - place.at).rotated(-place.angle);
    zone.outline.iter().map(move |ring| ring.iter().map(inside).collect())
}
