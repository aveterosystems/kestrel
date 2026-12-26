//! What has to be checked again after a change.

use std::collections::HashSet;

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Rect, Zone};
use ecad_rules::{Change, Item, ItemId, Rules};
use rayon::prelude::*;

use super::Scene;
use super::checks::{Subject, is_free};
use super::scene::{Tile, bounds};

/// A box where something is not as it was, and the layers that it is on.
pub(super) type Place = (LayerSet, Rect);

/// The places of everything that went or came.
pub(super) fn places(old: &Rules, new: &Rules, change: &Change) -> Vec<Place> {
    let whole = |zone: &Zone| (zone.layers, Rect::around(zone.outline.iter().flatten().copied()));
    let filled_again = change.went.iter().filter(|id| zone(old, **id).is_some());
    let filled_again: HashSet<ItemId> = filled_again.filter_map(|&id| change.now(id)).collect();
    let went = change.went.par_iter().flat_map_iter(|&id| {
        // Zones that were only filled again are not as they were where their outlines differ, which is
        // mostly near what else has changed.
        let places = match (zone(old, id), change.now(id).and_then(|id| zone(new, id))) {
            (Some(before), Some(after)) => fill_places(before, after),
            (before, _) => before.map(whole).into_iter().collect(),
        };
        places.into_iter().chain(bounds(old, id))
    });
    let came = change.came.par_iter().filter(|id| !filled_again.contains(id));
    let came = came.flat_map_iter(|&id| zone(new, id).map(whole).into_iter().chain(bounds(new, id)));
    went.chain(came).collect()
}

fn zone(rules: &Rules, id: ItemId) -> Option<&Zone> {
    match id.find(rules.board()) {
        Some(Item::Zone(zone, _)) => Some(zone),
        _ => None,
    }
}

/// The boxes round every run of sides that only one of the two has.
fn fill_places(old: &Zone, new: &Zone) -> Vec<Place> {
    let layers: LayerSet = old.fills.iter().chain(&new.fills).map(|fill| fill.layer).collect();
    let of_layer = |layer: LayerId| {
        let [old, new] = [old, new].map(|zone| {
            let fills = zone.fills.iter().filter(move |fill| fill.layer == layer);
            fills.map(|fill| &fill.outline[..]).collect::<Vec<_>>()
        });
        let only = runs(&old, &new).into_iter().chain(runs(&new, &old));
        only.map(move |run| (std::iter::once(layer).collect(), run))
            .collect::<Vec<Place>>()
    };
    layers.iter().flat_map(of_layer).collect()
}

/// The boxes round the runs of sides of `rings` that `others` do not have.
fn runs(rings: &[&[Point]], others: &[&[Point]]) -> Vec<Rect> {
    fn sides<'a>(ring: &'a [Point]) -> impl Iterator<Item = (Point, Point)> + 'a {
        ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
    }
    let known: HashSet<(Point, Point)> = others.iter().flat_map(|ring| sides(ring)).collect();
    let mut runs = Vec::new();
    for ring in rings {
        let mut run = Rect::EMPTY;
        for (a, b) in sides(ring) {
            if !known.contains(&(a, b)) {
                run.add(a);
                run.add(b);
            } else if !run.is_empty() {
                runs.push(std::mem::replace(&mut run, Rect::EMPTY));
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
    }
    runs
}

/// What has to be checked again, and what still holds.
pub(super) struct Stale {
    items: HashSet<ItemId>,
    nets: HashSet<NetId>,
    /// The nets judged as a whole that have something new beside or between them: differential pairs, and nets
    /// checked for crosstalk.
    wholes: HashSet<NetId>,
    tiles: HashSet<Tile>,
}

impl Stale {
    /// `nets` are those whose copper is not joined as it was, and `reach` is as far as any check looks.
    pub fn new(scene: &Scene, change: &Change, mut places: Vec<Place>, nets: Vec<NetId>, reach: Nm) -> Self {
        add_free_pads(scene, change, &mut places);
        if scene.rules.depend_on_ways() {
            let ids = nets.iter().flat_map(|&net| scene.net(net)).map(|(id, _)| id);
            places.extend(ids.flat_map(|id| bounds(scene.rules, id)).collect::<Vec<_>>());
        }
        let near = places.par_iter().flat_map_iter(|(_, place)| scene.near(place, reach));
        let mut items: HashSet<ItemId> = near.collect();
        items.extend(&change.came);
        Self {
            items,
            wholes: wholes(scene, &nets, &places, reach),
            tiles: places
                .iter()
                .flat_map(|(layers, place)| layers.iter().flat_map(move |layer| Tile::seeing(layer, place)))
                .collect(),
            nets: nets.into_iter().chain([NetId::NONE]).collect(),
        }
    }

    /// Every item that some check may have to look at.
    pub fn items(&self, scene: &Scene) -> Vec<ItemId> {
        let on_nets = self.nets.iter().flat_map(|&net| scene.net(net)).map(|(id, _)| id);
        let mut items: Vec<ItemId> = self.items.iter().copied().chain(on_nets).collect();
        items.sort_unstable();
        items.dedup();
        items
    }

    pub fn has(&self, subject: Subject) -> bool {
        match subject {
            Subject::Item(id) => self.items.contains(&id),
            Subject::Joined(id, net) => self.items.contains(&id) || self.nets.contains(&net),
            Subject::Net(net) => self.nets.contains(&net) || self.wholes.contains(&net),
            Subject::Tile(tile) => self.tiles.contains(&tile),
            Subject::Board => true,
        }
    }
}

/// A free pad takes the net of the first track on it, which counts for all that is near the pad.
fn add_free_pads(scene: &Scene, change: &Change, places: &mut Vec<Place>) {
    let is_track = |id: &&ItemId| matches!(id, ItemId::Track(_) | ItemId::Via(_));
    if !change.went.iter().chain(&change.came).any(|id| is_track(&id)) {
        return;
    }
    let near = places.iter().flat_map(|(_, place)| scene.near(place, 0));
    let free: HashSet<ItemId> = near
        .filter(|&id| scene.item(id).is_some_and(|item| is_free(scene, item)))
        .collect();
    places.extend(free.into_iter().flat_map(|id| bounds(scene.rules, id)));
}

/// Pairs and nets checked for crosstalk whose copper is not the same, or that have a change within `reach` of the box
/// round them.
fn wholes(scene: &Scene, nets: &[NetId], places: &[Place], reach: Nm) -> HashSet<NetId> {
    let crosstalk = scene.rules.signal_checks().crosstalk;
    let all = (0..scene.board.nets.len()).into_par_iter().map(|n| NetId(n as u32));
    let stale = all.filter(|&net| {
        let pair = scene.rules.pair(net).map(|pair| pair.other);
        if pair.is_none() && !(crosstalk && scene.rules.checks_signals(net)) {
            return false;
        }
        if nets.contains(&net) || pair.is_some_and(|other| nets.contains(&other)) {
            return true;
        }
        let items = scene
            .net(net)
            .chain(pair.into_iter().flat_map(|other| scene.net(other)));
        let boxes = items.flat_map(|(id, _)| bounds(scene.rules, id));
        let around = boxes
            .fold(Rect::EMPTY, |all, (_, bounds)| all.union(bounds))
            .grown(reach);
        places.iter().any(|(_, place)| place.intersects(&around))
    });
    stale.collect()
}
