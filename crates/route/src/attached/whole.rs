//! Copper that goes along as it is: vias in pads, tracks that lead only from one thing that moves to another, and
//! the track and via of a fan-out.

use std::collections::HashSet;

use ecad_edit::Item;
use ecad_model::{LayerId, Point};
use ecad_rules::ItemId;

use super::item_of;
use super::moving::{Moving, touching};
use crate::route::ends;
use crate::world::World;

/// Adds it to what moves, and gives it.
pub(super) fn take_along(world: &World, moving: &mut Moving) -> Vec<Item> {
    let mut along = vias_in_pads(world, moving);
    let mut loose = HashSet::new();
    let starts: Vec<u32> = moving.copper.iter().flat_map(|&n| touching(world, n)).collect();
    let mut found = Vec::new();
    for start in starts {
        let id = world.thing(start).id;
        if item_of(id).is_none() || moving.ids.contains(&id) || loose.contains(&id) || found.contains(&id) {
            continue;
        }
        let cluster = Cluster::from(world, moving, id, &loose);
        if cluster.goes_along() {
            found.extend(cluster.items);
        } else {
            loose.extend(cluster.items);
        }
    }
    for id in found {
        moving.take(world, id);
        along.extend(item_of(id));
    }
    along
}

fn vias_in_pads(world: &World, moving: &mut Moving) -> Vec<Item> {
    let touched = moving.copper.iter().flat_map(|&n| touching(world, n));
    let vias = touched.map(|n| world.thing(n).id).filter(|id| {
        let is_new = !moving.ids.contains(id) && !moving.is_held(*id);
        matches!(id, ItemId::Via(_)) && is_new
    });
    let mut vias: Vec<ItemId> = vias.collect();
    vias.sort_unstable();
    vias.dedup();
    vias.iter().for_each(|&id| moving.take(world, id));
    vias.into_iter().filter_map(item_of).collect()
}

/// Tracks and vias that hang together without what moves.
#[derive(Default)]
struct Cluster {
    items: Vec<ItemId>,
    /// What of the things that move it is joined to.
    meets: HashSet<ItemId>,
    layers: HashSet<LayerId>,
    has_via: bool,
    /// Whether a track has an end away from what moves.
    sticks_out: bool,
    /// Whether it leads to something that stays.
    is_loose: bool,
}

impl Cluster {
    /// Goes along everything that is joined, as far as the first thing that stays.
    fn from(world: &World, moving: &Moving, start: ItemId, loose: &HashSet<ItemId>) -> Self {
        let mut cluster = Self::default();
        let (mut open, mut known) = (vec![start], HashSet::from([start]));
        while let Some(id) = open.pop() {
            cluster.items.push(id);
            cluster.has_via |= matches!(id, ItemId::Via(_));
            if let ItemId::Track(n) = id {
                let track = &world.board().tracks[n as usize];
                let (start, end) = ends(track);
                cluster.layers.insert(track.layer);
                cluster.sticks_out |= [start, end].iter().any(|&at| !moving.has(world, track, at));
            }
            for other in moving.things(id).iter().flat_map(|&n| touching(world, n)) {
                let other = world.thing(other).id;
                if moving.ids.contains(&other) {
                    cluster.meets.insert(other);
                } else if matches!(other, ItemId::Zone(_)) || !meets_outside(world, moving, id, other) {
                    // Areas are filled again, and what is joined only by a pad that moves is no way on.
                } else if item_of(other).is_none() || moving.is_held(other) || loose.contains(&other) {
                    cluster.is_loose = true;
                } else if known.insert(other) {
                    open.push(other);
                }
            }
            cluster.is_loose |= moving.is_held(id);
            if cluster.is_loose {
                break;
            }
        }
        cluster.items.extend(open);
        cluster
    }

    fn goes_along(&self) -> bool {
        let is_fan_out = self.has_via && self.layers.len() <= 1;
        !self.is_loose && (self.meets.len() > 1 || is_fan_out || !self.sticks_out)
    }
}

/// Whether two things that touch also do so away from copper that moves.
fn meets_outside(world: &World, moving: &Moving, a: ItemId, b: ItemId) -> bool {
    let (ItemId::Track(a), ItemId::Track(b)) = (a, b) else {
        return true;
    };
    let track = |n: u32| &world.board().tracks[n as usize];
    let (a, b) = (track(a), track(b));
    let copper = [a, b].map(ecad_rules::shape::track);
    let [(a0, a1), (b0, b1)] = [ends(a), ends(b)];
    let on = |p: &Point, n: usize| copper[n].contains(*p);
    let of_a = [a0, a1].into_iter().filter(|p| on(p, 1));
    let joints: Vec<Point> = of_a.chain([b0, b1].into_iter().filter(|p| on(p, 0))).collect();
    // Tracks that cross have no end there.
    joints.is_empty() || joints.iter().any(|&at| !moving.has(world, a, at))
}
