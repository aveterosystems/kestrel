//! All copper of a board, with a tree to find what is near what.

use std::ops::{Index, IndexMut};

use ecad_model::Rect;
use rayon::prelude::*;
use rstar::{AABB, RTree, RTreeObject};

use crate::item::{Item, Slot};

#[derive(Clone, Default)]
pub(crate) struct Items {
    /// Slots of items that are gone stay empty until something new takes them.
    slots: Vec<Option<Item>>,
    empty: Vec<Slot>,
    tree: RTree<Spot>,
}

/// Where an item is, for the tree.
#[derive(Clone, Copy, PartialEq)]
struct Spot {
    slot: Slot,
    area: AABB<[f64; 2]>,
}

impl RTreeObject for Spot {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.area
    }
}

/// The tree works out areas, which would not fit in whole numbers for a damaged file.
fn area(r: &Rect) -> AABB<[f64; 2]> {
    AABB::from_corners([r.min.x as f64, r.min.y as f64], [r.max.x as f64, r.max.y as f64])
}

impl Items {
    /// How many slots there are, empty ones included.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Slot, &Item)> {
        let slots = self.slots.iter().enumerate();
        slots.filter_map(|(slot, item)| Some((slot as Slot, item.as_ref()?)))
    }

    /// Takes items out, and gives back who touched them.
    pub fn remove(&mut self, slots: &[Slot]) -> Vec<Slot> {
        let mut neighbours = Vec::new();
        for &slot in slots {
            if let Some(item) = self.slots[slot as usize].take() {
                let area = area(&item.bounds);
                self.tree.remove(&Spot { slot, area });
                neighbours.extend(item.touching);
                self.empty.push(slot);
            }
        }
        neighbours.sort_unstable();
        neighbours.dedup();
        neighbours.retain(|&n| self.slots[n as usize].is_some());
        for &n in &neighbours {
            let mut touching = std::mem::take(&mut self[n].touching);
            touching.retain(|&other| self.slots[other as usize].is_some());
            self[n].touching = touching;
        }
        neighbours
    }

    /// Puts items in, and finds what each of them touches.
    pub fn add(&mut self, items: Vec<Item>) -> Vec<Slot> {
        let mut is_new = vec![false; self.slots.len() + items.len()];
        let (mut slots, mut spots) = (Vec::with_capacity(items.len()), Vec::with_capacity(items.len()));
        for item in items {
            let area = area(&item.bounds);
            let slot = self.empty.pop().unwrap_or(self.slots.len() as Slot);
            match self.slots.get_mut(slot as usize) {
                Some(place) => *place = Some(item),
                None => self.slots.push(Some(item)),
            }
            is_new[slot as usize] = true;
            slots.push(slot);
            spots.push(Spot { slot, area });
        }
        if self.tree.size() == 0 {
            self.tree = RTree::bulk_load(spots);
        } else {
            spots.into_iter().for_each(|spot| self.tree.insert(spot));
        }
        let found: Vec<Vec<Slot>> = slots.par_iter().map(|&slot| self.touching(slot, &is_new)).collect();
        for (&slot, others) in slots.iter().zip(found) {
            for other in others {
                self[slot].touching.push(other);
                self[other].touching.push(slot);
            }
        }
        slots
    }

    /// What a new item touches. Of two new ones, only the first finds the other.
    fn touching(&self, slot: Slot, is_new: &[bool]) -> Vec<Slot> {
        let item = &self[slot];
        self.tree
            .locate_in_envelope_intersecting(area(&item.bounds))
            .map(|spot| spot.slot)
            .filter(|&other| other > slot || !is_new[other as usize])
            .filter(|&other| !same_zone(item, &self[other]) && item.meets(&self[other]).is_some())
            .collect()
    }

    /// What an item is joined to: all it touches and what its part joins it to, unless both hold on to different nets.
    pub fn joined(&self, slot: Slot) -> impl Iterator<Item = (Slot, &Item)> {
        let item = &self[slot];
        let named = |&other: &Slot| (other, &self[other]);
        let touching = item
            .touching
            .iter()
            .map(named)
            .filter(|(_, other)| item.may_join(other));
        let inside = item
            .inside
            .iter()
            .map(named)
            .filter(|(_, other)| !item.keeps_apart(other));
        touching.chain(inside)
    }

    /// The same, but only what counts as the same net.
    pub fn connected(&self, slot: Slot) -> impl Iterator<Item = (Slot, &Item)> {
        let net = self[slot].carried;
        self.joined(slot).filter(move |(_, other)| other.carried == net)
    }
}

/// Two pieces that one zone was filled with were kept apart on purpose, even if a corner touches.
fn same_zone(a: &Item, b: &Item) -> bool {
    use crate::ItemId::Fill;
    matches!((a.id, b.id), (Fill { zone: a, .. }, Fill { zone: b, .. }) if a == b)
}

impl Index<Slot> for Items {
    type Output = Item;

    fn index(&self, slot: Slot) -> &Item {
        self.slots[slot as usize]
            .as_ref()
            .expect("a slot is only kept while its item is there")
    }
}

impl IndexMut<Slot> for Items {
    fn index_mut(&mut self, slot: Slot) -> &mut Item {
        self.slots[slot as usize]
            .as_mut()
            .expect("a slot is only kept while its item is there")
    }
}
