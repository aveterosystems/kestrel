//! What of a sheet is under a point or in a box.

use ecad_model::*;
use ecad_nets::Item;
use rstar::AABB;

use super::{SheetScene, SheetView};
use crate::geometry::Solid;

/// Which of several things at one place is meant, the likeliest first, and how far off it can be.
fn rank(item: Item, slack: f64) -> (u32, f64) {
    match item {
        // A pin ends at its symbol, so it takes a little less than a wire does.
        Item::Pin(..) => (0, 0.7 * slack),
        Item::Symbol(_) => (1, 0.0),
        Item::Label(_) | Item::SheetPin(..) => (2, 0.0),
        Item::Wire(_) | Item::Junction(_) | Item::BusEntry(_) | Item::NoConnect(_) => (3, slack),
        Item::Sheet(_) => (4, 0.0),
        Item::Field(..) | Item::Text(_) => (5, 0.0),
        Item::Shape(_) => (6, slack),
    }
}

impl SheetScene {
    fn near(&self, area: &Rect) -> impl Iterator<Item = &(Item, Solid)> {
        let area = AABB::from_corners([area.min.x, area.min.y], [area.max.x, area.max.y]);
        let found = self.index.locate_in_envelope_intersecting(area);
        found.map(|e| &self.hits[e.data as usize])
    }

    /// What can be clicked at a place, the likeliest first. `tolerance` is in pixels.
    pub fn pick(&self, view: &SheetView, at: Point, tolerance: f64) -> Vec<Item> {
        let slack = (tolerance / view.camera.scale).min(1e15);
        let mut found: Vec<(u32, f64, Item)> = self
            .near(&Rect::around([at]).grown(slack.ceil() as Nm))
            .filter_map(|(item, solid)| {
                let (rank, reach) = rank(*item, slack);
                let miss = solid.distance(at).max(0.0);
                let size = solid.bounds().max - solid.bounds().min;
                // Of two things one inside the other, the smaller one is meant.
                let then = if reach > 0.0 && miss > 0.0 {
                    miss
                } else if rank == 3 || rank == 0 {
                    0.0
                } else {
                    size.x as f64 * size.y as f64
                };
                (miss <= reach).then_some((rank, then, *item))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut out: Vec<Item> = vec![];
        for (.., item) in found {
            if !out.contains(&item) {
                out.push(item);
            }
        }
        out
    }

    /// Everything that lies inside a box, or that it touches.
    pub fn pick_box(&self, area: Rect, touching: bool) -> Vec<Item> {
        let whole = |r: Rect| area.contains(r.min) && area.contains(r.max);
        let mut out: Vec<Item> = self
            .near(&area)
            .filter(|(item, solid)| whole(self.item_bounds(*item)) || touching && solid.touches(&area))
            .map(|h| h.0)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}
