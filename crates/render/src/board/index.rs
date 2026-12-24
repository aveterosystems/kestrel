//! Finds what lies near a place without looking at everything.

use ecad_model::*;
use rayon::prelude::*;
use rstar::{AABB, RTree, RTreeObject};

use super::items::{Item, bounds, solids};

pub(crate) struct Index(RTree<Entry>);

/// An item, the box around it, and the layers it shows on.
pub(crate) struct Entry {
    pub bounds: Rect,
    pub item: Item,
    pub layers: LayerSet,
}

impl Index {
    /// Finds the bounds of everything on the board.
    pub fn build(board: &Board) -> Self {
        let mut all = own_items(board);
        for (i, f) in (0..).zip(board.footprints.iter()) {
            part_items(i, f, &mut all);
        }
        let entry = |(item, layers)| {
            let bounds = bounds(&solids(board, item));
            (!bounds.is_empty()).then_some(Entry { bounds, item, layers })
        };
        Self(RTree::bulk_load(all.into_par_iter().filter_map(entry).collect()))
    }

    /// The box around everything.
    pub fn bounds(&self) -> Rect {
        self.0.iter().fold(Rect::EMPTY, |r, e| r.union(e.bounds))
    }

    /// What has bounds that touch an area.
    pub fn near(&self, area: &Rect) -> impl Iterator<Item = &Entry> {
        self.0.locate_in_envelope_intersecting(envelope(area))
    }
}

/// What lies on the board itself, with the layers each shows on.
fn own_items(board: &Board) -> Vec<(Item, LayerSet)> {
    let mut out = vec![];
    out.extend(
        (0..)
            .zip(board.tracks.iter())
            .map(|(i, t)| (Item::Track(i), one(t.layer))),
    );
    out.extend((0..).zip(board.vias.iter()).map(|(i, v)| (Item::Via(i), v.pads)));
    out.extend((0..).zip(board.zones.iter()).map(|(i, z)| (Item::Zone(i), z.layers)));
    out.extend(
        (0..)
            .zip(board.shapes.iter())
            .map(|(i, s)| (Item::Shape(i), one(s.layer))),
    );
    let texts = (0..).zip(board.texts.iter()).filter(|(_, t)| t.visible);
    out.extend(texts.map(|(i, t)| (Item::Text(i), one(t.layer))));
    out
}

/// A footprint and everything in it.
fn part_items(i: u32, f: &Footprint, out: &mut Vec<(Item, LayerSet)>) {
    out.extend((0..).zip(&f.pads).map(|(k, p)| (Item::Pad(i, k), p.layers)));
    let drawn = f.shapes.iter().map(|s| s.layer);
    let everything = drawn.chain(f.pads.iter().flat_map(|p| p.layers.iter()));
    out.push((Item::Footprint(i), everything.collect()));
    let fields = (0..)
        .zip(&f.properties)
        .filter_map(|(k, p)| Some((Item::Property(i, k), p.text.as_ref()?)));
    let texts = (0..).zip(f.texts.iter()).map(|(k, t)| (Item::PartText(i, k), t));
    let written = fields.chain(texts).filter(|(_, t)| t.visible);
    out.extend(written.map(|(item, t)| (item, one(t.layer))));
    out.extend((0..).zip(f.zones.iter()).map(|(k, z)| (Item::PartZone(i, k), z.layers)));
}

fn one(layer: LayerId) -> LayerSet {
    [layer].into_iter().collect()
}

impl RTreeObject for Entry {
    type Envelope = AABB<[Nm; 2]>;
    fn envelope(&self) -> Self::Envelope {
        envelope(&self.bounds)
    }
}

fn envelope(r: &Rect) -> AABB<[Nm; 2]> {
    AABB::from_corners([r.min.x, r.min.y], [r.max.x, r.max.y])
}
