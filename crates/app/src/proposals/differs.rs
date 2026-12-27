//! What differs between two boards that share no numbers, as one has other copper layers: parts, tracks, vias and areas.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use ecad_edit::{Change, Item};
use ecad_model::{Board, LayerId, NetId, TrackShape, Zone};

/// The changes that lead from one to the other. Something that has moved is gone and new, but for parts.
pub(super) fn differs(before: &Board, after: &Board) -> Change {
    let mut change = Change {
        relayered: true,
        ..Change::default()
    };
    parts(before, after, &mut change);
    let tracks = |board: &Board| {
        board
            .tracks
            .iter()
            .map(|track| {
                let (kind, points) = match track.shape {
                    TrackShape::Line { start, end } => (0, [start, end, end]),
                    TrackShape::Arc(arc) => (1, [arc.start, arc.mid, arc.end]),
                };
                (
                    kind,
                    points.map(|p| (p.x, p.y)),
                    track.width,
                    layer(board, track.layer),
                    net(board, track.net),
                )
            })
            .collect()
    };
    others(tracks(before), tracks(after), Item::Track, &mut change);
    let vias = |board: &Board| {
        board
            .vias
            .iter()
            .map(|via| {
                let span = (layer(board, via.span.0), layer(board, via.span.1));
                (via.at.x, via.at.y, via.size, via.drill, span, net(board, via.net))
            })
            .collect()
    };
    others(vias(before), vias(after), Item::Via, &mut change);
    let areas = |board: &Board| board.zones.iter().map(|zone| area(board, zone)).collect();
    others(areas(before), areas(after), Item::Zone, &mut change);
    change
}

/// Parts are the same by their uuid.
fn parts(before: &Board, after: &Board, change: &mut Change) {
    let was: HashMap<&str, usize> = before
        .footprints
        .iter()
        .enumerate()
        .map(|(n, part)| (&*part.uuid, n))
        .collect();
    let mut stay = HashSet::new();
    for (n, part) in after.footprints.iter().enumerate() {
        let Some(&old) = was.get(&*part.uuid) else {
            change.added.push(Item::Footprint(n as u32));
            continue;
        };
        stay.insert(old);
        let old = &before.footprints[old];
        if (old.place, old.side) != (part.place, part.side) {
            change.changed.push(Item::Footprint(n as u32));
        }
    }
    let gone = (0..before.footprints.len()).filter(|n| !stay.contains(n));
    change.removed.extend(gone.map(|n| Item::Footprint(n as u32)));
}

/// Things that are the same if all that is looked at is.
fn others<K: Hash + Eq>(before: Vec<K>, after: Vec<K>, item: fn(u32) -> Item, change: &mut Change) {
    let missing = |of: &[K], from: &[K]| {
        let there: HashSet<&K> = from.iter().collect();
        let missing = of.iter().enumerate().filter(|(_, one)| !there.contains(one));
        missing.map(|(n, _)| item(n as u32)).collect::<Vec<_>>()
    };
    change.removed.extend(missing(&before, &after));
    change.added.extend(missing(&after, &before));
}

type Area = (u128, Vec<(i64, i64)>, Vec<String>, String);

fn area(board: &Board, zone: &Zone) -> Area {
    let corners = zone.outline.iter().flatten().map(|p| (p.x, p.y)).collect();
    let layers = (0..board.layers.len())
        .map(|n| LayerId(n as u8))
        .filter(|&id| zone.layers.contains(id));
    let layers = layers.map(|id| layer(board, id)).collect();
    (zone.uuid, corners, layers, net(board, zone.net))
}

fn layer(board: &Board, layer: LayerId) -> String {
    board
        .layers
        .get(usize::from(layer.0))
        .map_or_else(String::new, |layer| layer.name.to_string())
}

fn net(board: &Board, net: NetId) -> String {
    board
        .nets
        .get(net.0 as usize)
        .map_or_else(String::new, |net| net.name.to_string())
}
