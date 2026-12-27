//! What moves, and what copper touches it.

use std::collections::{HashMap, HashSet};

use ecad_edit::{Groups, Item};
use ecad_model::{LayerId, Point, Track, TrackShape};
use ecad_rules::ItemId;

use crate::route::only;
use crate::world::{Kind, World};

pub(super) struct Moving {
    pub ids: HashSet<ItemId>,
    /// The copper of what moves, by its place in the world.
    pub copper: Vec<u32>,
    /// Those of a track or via. One that is not the same on all layers has several.
    things: HashMap<ItemId, Vec<u32>>,
    /// Tracks and vias that are locked or in a group stay as they are.
    held: HashSet<ItemId>,
}

impl Moving {
    pub fn new(world: &World, items: &[Item]) -> Self {
        let items: HashSet<Item> = items.iter().copied().collect();
        let groups = Groups::on(world.board());
        let mut moving = Self {
            ids: HashSet::new(),
            copper: Vec::new(),
            things: HashMap::new(),
            held: HashSet::new(),
        };
        for n in 0..world.len() as u32 {
            let id = world.thing(n).id;
            if whole_item(id).is_some_and(|item| items.contains(&item)) {
                moving.add(world, n);
            } else if let ItemId::Track(_) | ItemId::Via(_) = id {
                let is_held = |item| groups.is_locked(item) || groups.outermost(item, None).is_some();
                if whole_item(id).is_some_and(is_held) {
                    moving.held.insert(id);
                }
            }
            if let ItemId::Track(_) | ItemId::Via(_) = id {
                moving.things.entry(id).or_default().push(n);
            }
        }
        moving
    }

    fn add(&mut self, world: &World, n: u32) {
        let thing = world.thing(n);
        self.ids.insert(thing.id);
        if thing.kind == Kind::Copper && thing.net.0 != 0 && !thing.is_cut {
            self.copper.push(n);
        }
    }

    /// Takes a track or via along as well.
    pub fn take(&mut self, world: &World, id: ItemId) {
        for n in self.things.get(&id).cloned().unwrap_or_default() {
            self.add(world, n);
        }
    }

    pub fn things(&self, id: ItemId) -> &[u32] {
        self.things.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn is_held(&self, id: ItemId) -> bool {
        self.held.contains(&id)
    }

    /// Whether copper that moves is at a place of a track.
    pub fn has(&self, world: &World, track: &Track, at: Point) -> bool {
        let mut near = world.near(at, at, 1, only(track.layer));
        near.any(|n| {
            let thing = world.thing(n);
            self.ids.contains(&thing.id)
                && thing.is_copper_of(track.net)
                && thing.body(world.board()).copper.contains(at)
        })
    }
}

/// The copper of the same net that touches a thing.
pub(super) fn touching(world: &World, n: u32) -> Vec<u32> {
    let (thing, board) = (world.thing(n), world.board());
    let copper = &thing.body(board).copper;
    let (a, b, reach) = match thing.id.find(board) {
        Some(ecad_rules::Item::Track(Track {
            shape: TrackShape::Line { start, end },
            width,
            ..
        })) => (*start, *end, width / 2 + 1),
        _ => {
            let (min, max) = (thing.bounds.min, thing.bounds.max);
            let middle = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
            (middle, middle, (max.x - min.x).max(max.y - min.y) / 2 + 1)
        }
    };
    let near = world.near(a, b, reach, thing.rings);
    near.filter(|&m| {
        let other = world.thing(m);
        other.id != thing.id
            && other.is_copper_of(thing.net)
            && other.rings.0 & thing.rings.0 != 0
            && other.body(board).copper.touches(copper)
    })
    .collect()
}

/// Whether a thing has copper on a layer now, on a board where it may have been turned over.
pub(super) fn is_on(id: ItemId, layer: LayerId, board: &ecad_model::Board) -> bool {
    id.find(board).is_some_and(|item| item.layers(board).contains(layer))
}

/// What a thing is a part of, as it is moved.
fn whole_item(id: ItemId) -> Option<Item> {
    match id {
        ItemId::Zone(n) => Some(Item::Zone(n)),
        ItemId::Shape(n) => Some(Item::Shape(n)),
        ItemId::Text(n) => Some(Item::Text(n)),
        _ => super::item_of(id).or(id.footprint().map(Item::Footprint)),
    }
}
