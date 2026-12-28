//! What is left of tracks once parts have moved away from them: ends that nothing meets any more, and what now lies too
//! close to a pad.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_edit::Item;
use ecad_model::{Board, NetId, Point};
use ecad_rules::shape::Outline;
use ecad_rules::{Constraint, ItemId};

use crate::world::{Kind, World};

/// The tracks and vias that are of no use on `now`, the board after some of its parts moved, and were `before`: those
/// in the way of the moved pads, and then those that lead nowhere, up to where something else joins them, or to no pad at all. What is
/// locked stays.
pub fn stranded(before: &Board, now: &World, moved: &[usize]) -> Vec<Item> {
    let board = now.board();
    let mut gone: BTreeSet<Item> = in_the_way(now, moved);
    let of_parts = moved.iter().flat_map(|&part| &before.footprints[part].pads);
    let nets = gone.iter().filter_map(|&item| net_of(board, item));
    let nets: BTreeSet<NetId> = of_parts.map(|pad| pad.net).chain(nets).collect();
    let was: BTreeSet<Item> = {
        let joined = Connectivity::new(&without(before, &BTreeSet::new()).0);
        let loose = joined.loose_ends().into_iter().map(|end| end.item);
        loose.chain(adrift(&joined, &nets)).filter_map(item_of).collect()
    };
    loop {
        let (left, tracks, vias) = without(board, &gone);
        let joined = Connectivity::new(&left);
        // Ends of tracks that lie in a pad or a via as well, as these are all that holds some vias.
        let loose = joined.dangling_tracks().into_iter().chain(joined.loose_ends());
        let loose = loose.map(|end| end.item).chain(adrift(&joined, &nets));
        let numbered = loose.filter_map(|item| match item {
            Joined::Track(n) => tracks.get(n).copied(),
            Joined::Via(n) => vias.get(n).copied(),
            _ => None,
        });
        let is_stranded = |item: &Item| {
            let is_near = net_of(board, *item).is_some_and(|net| nets.contains(&net));
            is_near && !was.contains(item) && !item.is_locked(board)
        };
        let more: Vec<Item> = numbered.filter(is_stranded).collect();
        if more.is_empty() {
            return gone.into_iter().collect();
        }
        gone.extend(more);
    }
}

/// Tracks and vias of other nets that are closer to a pad of these parts than the rules allow, and vias of any net with
/// their hole too close to that of the pad.
fn in_the_way(world: &World, parts: &[usize]) -> BTreeSet<Item> {
    let (board, rules) = (world.board(), world.rules());
    let gaps = [Constraint::Clearance, Constraint::HoleClearance, Constraint::HoleToHole];
    let largest = gaps.map(|gap| rules.largest(gap)).into_iter().max().unwrap_or(0);
    let mut found = BTreeSet::new();
    for n in 0..world.len() as u32 {
        let pad = world.thing(n);
        let ItemId::Pad(part, _) = pad.id else { continue };
        if !parts.contains(&(part as usize)) {
            continue;
        }
        let middle = Point::new(
            i64::midpoint(pad.bounds.min.x, pad.bounds.max.x),
            i64::midpoint(pad.bounds.min.y, pad.bounds.max.y),
        );
        let reach = largest + middle.distance(pad.bounds.max).ceil() as i64;
        for other in world.near(middle, middle, reach, pad.layers) {
            let thing = world.thing(other);
            let item = match thing.id {
                ItemId::Track(n) => Item::Track(n),
                ItemId::Via(n) => Item::Via(n),
                _ => continue,
            };
            if thing.kind != Kind::Copper || item.is_locked(board) {
                continue;
            }
            if is_too_close(world, n, other) {
                found.insert(item);
            }
        }
    }
    found
}

/// Whether a track or via is closer to a pad than the rules allow, by the numbers of the two things.
fn is_too_close(world: &World, pad: u32, other: u32) -> bool {
    let (Some(a), Some(b)) = (world.item(pad), world.item(other)) else {
        return false;
    };
    let (board, pad, other) = (world.board(), world.thing(pad), world.thing(other));
    let mut layers = board.copper();
    let layer = layers.find(|&layer| pad.layers.contains(layer) && other.layers.contains(layer));
    let (own, its) = (pad.body(board), other.body(board));
    let is_near = |gap, one: Option<&Outline>, two: Option<&Outline>| {
        let least = world.rules().ask(gap, a, Some(b), layer).least().max(1) as f64;
        one.zip(two).is_some_and(|(one, two)| one.nearest(two, least).is_some())
    };
    if is_near(Constraint::HoleToHole, own.hole.as_ref(), its.hole.as_ref()) {
        return true;
    }
    let is_joined = pad.net != NetId::NONE && other.is_copper_of(pad.net);
    !is_joined
        && (is_near(Constraint::Clearance, Some(&own.copper), Some(&its.copper))
            || is_near(Constraint::HoleClearance, own.hole.as_ref(), Some(&its.copper)))
}

/// The copper of these nets in pieces without a pad or an area. Tracks between two pairs of vias go round in a ring, so
/// they have no end that would show it.
fn adrift(joined: &Connectivity, nets: &BTreeSet<NetId>) -> Vec<Joined> {
    let is_loose = |item: &Joined| matches!(item, Joined::Track(_) | Joined::Via(_));
    let pieces = nets.iter().flat_map(|&net| joined.clusters(net));
    pieces.filter(|piece| piece.iter().all(is_loose)).flatten().collect()
}

fn item_of(joined: Joined) -> Option<Item> {
    match joined {
        Joined::Track(n) => Some(Item::Track(n as u32)),
        Joined::Via(n) => Some(Item::Via(n as u32)),
        _ => None,
    }
}

fn net_of(board: &Board, item: Item) -> Option<NetId> {
    match item {
        Item::Track(n) => board.tracks.get(n as usize).map(|track| track.net),
        Item::Via(n) => board.vias.get(n as usize).map(|via| via.net),
        _ => None,
    }
}

/// The board without some of its tracks and vias, and which each of those left was. Teardrops go too: they are there for
/// a track, so one that ends in nothing else leads nowhere.
fn without(board: &Board, gone: &BTreeSet<Item>) -> (Board, Vec<Item>, Vec<Item>) {
    let stays = |item: &Item| !gone.contains(item);
    let tracks: Vec<Item> = (0..board.tracks.len() as u32).map(Item::Track).filter(stays).collect();
    let vias: Vec<Item> = (0..board.vias.len() as u32).map(Item::Via).filter(stays).collect();
    let mut left = board.clone();
    let kept = board.tracks.iter().zip((0..).map(Item::Track));
    left.tracks = Arc::new(kept.filter(|(_, item)| stays(item)).map(|(track, _)| *track).collect());
    let kept = board.vias.iter().zip((0..).map(Item::Via));
    left.vias = Arc::new(
        kept.filter(|(_, item)| stays(item))
            .map(|(via, _)| via.clone())
            .collect(),
    );
    Arc::make_mut(&mut left.zones).retain(|zone| !zone.teardrop);
    (left, tracks, vias)
}
