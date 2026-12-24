//! What can be clicked while a patch stands in for parts of a scene.

use ecad_model::*;

use super::{Item, Patch, Piece, Scene};
use crate::board::{View, scene::Owner};

impl Patch {
    /// As [`Scene::pick`], with the numbers items have now. `now` gives those for what the scene still shows.
    pub fn pick(
        &self,
        scene: &Scene,
        now: impl Fn(Item) -> Option<Item>,
        view: &View,
        at: Point,
        tolerance: f64,
    ) -> Vec<Item> {
        let mut hits = scene.hits(view, at, tolerance);
        hits.retain_mut(|h| self.keep(&mut h.item, &now));
        for piece in self.pieces.iter().flatten() {
            let own = piece.scene.hits(view, at, tolerance).into_iter();
            hits.extend(own.filter_map(|mut h| {
                h.item = piece.chosen.whole(h.item)?;
                Some(h)
            }));
        }
        hits.sort_by(|a, b| a.order(b));
        hits.into_iter().map(|h| h.item).collect()
    }

    /// As [`Scene::pick_box`], with the numbers items have now.
    pub fn pick_box(
        &self,
        scene: &Scene,
        now: impl Fn(Item) -> Option<Item>,
        view: &View,
        area: Rect,
        touching: bool,
    ) -> Vec<Item> {
        let mut out = scene.pick_box(view, area, touching);
        out.retain_mut(|item| self.keep(item, &now));
        let own = |p: &Piece| {
            let found = p.scene.pick_box(view, area, touching).into_iter();
            found.filter_map(|i| p.chosen.whole(i)).collect::<Vec<_>>()
        };
        out.extend(self.pieces.iter().flatten().flat_map(own));
        out.sort_unstable();
        out
    }

    /// Whether the scene still shows an item, which then gets the number it has now.
    fn keep(&self, item: &mut Item, now: &impl Fn(Item) -> Option<Item>) -> bool {
        let there = !self.hidden.owners.contains(&Owner::of(*item));
        let number = item.follow(now).filter(|_| there);
        number.is_some_and(|n| {
            *item = n;
            true
        })
    }
}
