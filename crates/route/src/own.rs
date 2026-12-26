//! What of a net joins at a place of the board as it is.

use ecad_model::{LayerSet, NetId, Nm, Point, Track, TrackShape};
use ecad_rules::ItemId;
use ecad_rules::shape::{Core, Outline, Part};

use crate::route::ends;
use crate::world::World;

/// The copper of one net.
#[derive(Clone, Copy)]
pub(crate) struct OwnCopper<'a> {
    pub world: &'a World,
    pub net: NetId,
}

impl OwnCopper<'_> {
    pub fn track(&self, n: u32) -> &Track {
        &self.world.board().tracks[n as usize]
    }

    /// What of the net has copper at a place, without `but`.
    pub fn at(&self, at: Point, layers: LayerSet, but: ItemId) -> Vec<ItemId> {
        self.touching(at, 0, layers, but)
    }

    /// What of the net touches a disc of copper, without `but`.
    pub fn touching(&self, at: Point, across: Nm, layers: LayerSet, but: ItemId) -> Vec<ItemId> {
        let disc = Outline::new(vec![Part::new(Core::Point(at), across as f64 / 2.0)]);
        let near = self.world.near(at, at, across / 2 + 1, layers);
        let own = near.filter_map(|n| {
            let thing = self.world.thing(n);
            let is_own = thing.is_copper_of(self.net) && thing.id != but;
            (is_own && thing.body(self.world.board()).copper.touches(&disc)).then_some(thing.id)
        });
        let mut own: Vec<ItemId> = own.collect();
        // What looks different on some of its layers is there once for each look.
        let mut known = std::collections::HashSet::new();
        own.retain(|id| known.insert(*id));
        own
    }

    pub fn leading_from(&self, at: Point, items: &[ItemId]) -> Vec<(u32, Point)> {
        let tracks = items.iter().filter_map(|item| match item {
            ItemId::Track(n) => Some((*n, other_end(self.track(*n), at)?)),
            _ => None,
        });
        tracks.collect()
    }
}

pub(crate) fn is_between(p: Point, a: Point, b: Point) -> bool {
    p.distance(a) + p.distance(b) <= a.distance(b) + 2.0
}

/// The end of a track that is not at `at`, if one of them is.
pub(crate) fn other_end(track: &Track, at: Point) -> Option<Point> {
    let (start, end) = ends(track);
    let is_at = |p: Point| p.distance(at) <= track.width as f64 / 2.0;
    match (is_at(start), is_at(end)) {
        (true, false) => Some(end),
        (false, true) => Some(start),
        _ => None,
    }
}

/// The piece of a straight track between two places. `None` for an arc, which is not cut.
pub(crate) fn part(track: &Track, a: Point, b: Point) -> Option<Option<Track>> {
    match track.shape {
        _ if a == b => Some(None),
        TrackShape::Arc(_) => None,
        TrackShape::Line { .. } => {
            let shape = TrackShape::Line { start: a, end: b };
            Some(Some(Track {
                shape,
                src: None,
                ..*track
            }))
        }
    }
}
