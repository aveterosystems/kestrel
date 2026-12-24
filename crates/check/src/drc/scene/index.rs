//! What is where on one layer.

use std::sync::Arc;

use ecad_model::{Nm, Rect};
use ecad_rules::ItemId;
use ecad_rules::shape::Outline;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

pub(in crate::drc) struct Entry {
    pub id: ItemId,
    pub outline: Arc<Outline>,
}

/// Things that can be found by their place.
#[derive(Default)]
pub(in crate::drc) struct Index {
    entries: Vec<Entry>,
    tree: RTree<GeomWithData<Rectangle<[f64; 2]>, u32>>,
}

fn corners(r: &Rect) -> [[f64; 2]; 2] {
    [[r.min.x as f64, r.min.y as f64], [r.max.x as f64, r.max.y as f64]]
}

impl Index {
    pub fn new(mut entries: Vec<Entry>) -> Self {
        entries.sort_by_key(|entry| entry.id);
        let filled = entries.iter().enumerate().filter(|(_, e)| !e.outline.is_empty());
        let boxes = filled.map(|(n, e)| {
            let [min, max] = corners(&e.outline.bounds);
            GeomWithData::new(Rectangle::from_corners(min, max), n as u32)
        });
        let tree = RTree::bulk_load(boxes.collect());
        Self { entries, tree }
    }

    /// Everything whose box is within `reach` of `place`.
    pub fn near<'s>(&'s self, place: &Rect, reach: Nm) -> impl Iterator<Item = &'s Entry> + use<'s> {
        let [min, max] = corners(&place.grown(reach));
        let found = self.tree.locate_in_envelope_intersecting(AABB::from_corners(min, max));
        found.map(|geometry| &self.entries[geometry.data as usize])
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// The outline of one thing.
    pub fn of(&self, id: ItemId) -> Option<&Outline> {
        let place = self.entries.binary_search_by_key(&id, |entry| entry.id).ok()?;
        Some(&self.entries[place].outline)
    }
}
