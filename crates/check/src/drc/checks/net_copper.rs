//! All copper of each net together, square by square, for necks and slivers that no item shows alone.

use std::collections::BTreeMap;

use ecad_model::NetId;
use ecad_rules::shape::Outline;
use ecad_rules::{Item, ItemId};

use super::super::polygon;
use super::super::scene::{Tile, is_flashed};
use super::{Check, Kind, Scene, Subject, necks, never_near, slivers};

pub(super) const NET_COPPER: Check = Check {
    kinds: &[Kind::ConnectionWidth, Kind::CopperSliver],
    subjects: |scene| Tile::all(scene).into_iter().map(Subject::Tile).collect(),
    reach: never_near,
    run: |scene, subject, out| {
        let Subject::Tile(tile) = subject else { return };
        let limit = necks::limit(scene);
        for (net, outlines) in nets(scene, &tile) {
            // One track, via or pad has no neck and no sliver.
            let is_plain =
                matches!(outlines[..], [(id, _)] if matches!(id, ItemId::Track(_) | ItemId::Via(_) | ItemId::Pad(..)));
            if is_plain {
                continue;
            }
            let rings = polygon::union_within(outlines.iter().map(|(_, outline)| *outline), &tile.window());
            slivers::find(&tile, &rings, out);
            // Copper without a net joins nothing.
            if limit > 0 && net != NetId::NONE {
                necks::find(scene, &tile, net, &rings, out);
            }
        }
    },
};

/// The copper in a tile, by net. Texts and the like count as copper without a net.
fn nets<'s>(scene: &'s Scene, tile: &Tile) -> BTreeMap<NetId, Vec<(ItemId, &'s Outline)>> {
    let mut nets: BTreeMap<NetId, Vec<_>> = BTreeMap::new();
    for entry in tile.entries(scene) {
        let Some(item) = scene.item(entry.id) else { continue };
        if has_ring(scene, item, tile) {
            let net = item.net(scene.board).unwrap_or(NetId::NONE);
            nets.entry(net).or_default().push((entry.id, &*entry.outline));
        }
    }
    nets
}

/// Whether a pad or via has copper on a layer that its hole goes through.
pub(super) fn has_ring(scene: &Scene, item: Item, tile: &Tile) -> bool {
    let machining = match item {
        Item::Pad(_, pad) => pad.machining.as_deref(),
        Item::Via(via) => via.machining.as_deref(),
        _ => None,
    };
    if scene.board.milled(machining, tile.layer).is_some() {
        return false;
    }
    match item {
        Item::Pad(_, pad) => is_flashed(pad, tile.layer, scene.copper()),
        Item::Via(via) => via.pads.contains(tile.layer),
        _ => true,
    }
}
