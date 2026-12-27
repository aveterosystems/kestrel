//! What is under a point, or inside a box.

use std::cmp::Ordering;

use ecad_model::*;

use super::{
    Scene, View,
    items::{Item, solids},
    layers::is_edge,
};
use crate::geometry;

/// Something that can be clicked, and how likely it is meant.
pub(super) struct Hit {
    pub item: Item,
    group: (u8, bool, bool, u8),
    rank: f64,
}

impl Hit {
    /// The likelier comes first.
    pub fn order(&self, other: &Self) -> Ordering {
        let ranks = self.rank.total_cmp(&other.rank);
        self.group
            .cmp(&other.group)
            .then(ranks)
            .then(self.item.cmp(&other.item))
    }
}

impl Scene {
    /// What can be clicked at a place, the likeliest first. `tolerance` is in pixels.
    pub fn pick(&self, view: &View, at: Point, tolerance: f64) -> Vec<Item> {
        let mut hits = self.hits(view, at, tolerance);
        hits.sort_by(Hit::order);
        hits.into_iter().map(|h| h.item).collect()
    }

    /// The same in any order.
    pub(super) fn hits(&self, view: &View, at: Point, tolerance: f64) -> Vec<Hit> {
        let slack = tolerance / view.camera.scale;
        let area = Rect::around([at]).grown(slack.min(1e15).ceil() as Nm);
        let near = if view.camera.flipped { Side::Bottom } else { Side::Top };
        self.index
            .near(&area)
            .filter(|e| strength(view, e.item) > 0.0 && e.layers.iter().any(|l| view.shows(&self.board, l)))
            .filter_map(|e| {
                // An area's edge is how KiCad picks it, and the only way to reach one that lies under a part.
                let edge = self.zone_edge(e.item, at).filter(|d| *d <= slack);
                let miss = match edge {
                    Some(d) => d,
                    None => self.miss(view, e.item, at)?,
                };
                if miss > slack {
                    return None;
                }
                // Copper on the active layer beats what shows through from another, and so do pads facing the user.
                let facing = |l: LayerId| self.board.layers.get(l.0 as usize).is_some_and(|l| l.side == near);
                // The outline goes through all layers. Behind the active one, a plane that ends on it would hide it.
                let front = e.layers.contains(view.active)
                    || matches!(e.item, Item::Pad(..)) && e.layers.iter().any(facing)
                    || e.layers.iter().any(|l| is_edge(&self.board, l));
                let (group, kind) = match e.item {
                    _ if edge.is_some() => (0, 5),
                    Item::Pad(..) => (0, 0),
                    Item::Via(_) => (0, 1),
                    Item::Track(_) => (0, 2),
                    Item::Text(_) | Item::Property(..) | Item::PartText(..) => (0, 3),
                    Item::Shape(_) => (0, 4),
                    Item::Footprint(_) => (1, 0),
                    Item::Zone(_) | Item::PartZone(..) => (2, 0),
                };
                // Of two things one inside the other, the smaller one is meant.
                let size = e.bounds.max - e.bounds.min;
                let rank = if group == 0 && miss > 0.0 {
                    miss
                } else {
                    size.x as f64 * size.y as f64
                };
                Some(Hit {
                    item: e.item,
                    group: (group, miss > 0.0, !front, kind),
                    rank,
                })
            })
            .collect()
    }

    /// How far a place is from an item, zero when on it. `None` when it cannot be clicked there.
    fn miss(&self, view: &View, item: Item, at: Point) -> Option<f64> {
        let zone = match item {
            Item::Zone(i) => self.board.zones.get(i as usize),
            Item::PartZone(i, k) => self.board.footprints.get(i as usize)?.zones.get(k as usize),
            _ => None,
        };
        // Inside an area only its fill can be clicked; one without fill is picked by its edge, as in KiCad.
        if let Some(z) = zone {
            let hit = |f: &ZoneFill| {
                view.shows(&self.board, f.layer) && geometry::inside(at, std::slice::from_ref(&f.outline))
            };
            return z.fills.iter().any(hit).then_some(0.0);
        }
        let d = solids(&self.board, item)
            .iter()
            .map(|s| s.distance(at))
            .fold(f64::MAX, f64::min)
            .max(0.0);
        // Parts are large, so only a click inside one counts.
        (!matches!(item, Item::Footprint(_)) || d == 0.0).then_some(d)
    }

    /// How far a place is from the outline of an area on the board.
    fn zone_edge(&self, item: Item, at: Point) -> Option<f64> {
        let Item::Zone(i) = item else { return None };
        let rings = &self.board.zones.get(i as usize)?.outline;
        let lines = rings.iter().flat_map(|r| geometry::edges(r));
        lines.map(|(a, b)| geometry::line_distance(at, a, b)).reduce(f64::min)
    }

    /// Everything that lies inside a box, or that it touches.
    pub fn pick_box(&self, view: &View, area: Rect, touching: bool) -> Vec<Item> {
        let whole = |r: &Rect| area.contains(r.min) && area.contains(r.max);
        let mut out: Vec<_> = self
            .index
            .near(&area)
            .filter(|e| strength(view, e.item) > 0.0 && e.layers.iter().any(|l| view.shows(&self.board, l)))
            .filter(|e| whole(&e.bounds) || touching && solids(&self.board, e.item).iter().any(|s| s.touches(&area)))
            .map(|e| e.item)
            .collect();
        out.sort_unstable();
        out
    }
}

fn strength(view: &View, item: Item) -> f32 {
    match item {
        Item::Track(_) => view.strengths.tracks,
        Item::Pad(..) => view.strengths.pads,
        Item::Via(_) => view.strengths.vias,
        _ => 1.0,
    }
}
