//! Copper from elsewhere that reaches further than ours would.
//!
//! An area that no edit has touched keeps the copper that its file came with. The areas beside it keep clear of the
//! copper that it should have, so new copper could come too close to such old copper.

use std::collections::BTreeSet;

use ecad_model::{Board, LayerId, LayerSet, Rect, Zone};
use ecad_rules::{Item, ItemId};
use rayon::prelude::*;

use super::Filled;
use crate::outline::TOLERANCE;
use crate::pour::reach;
use crate::region::{Corner, Region, turned_out};

impl Filled {
    /// The areas whose copper on `had`, which is the same board with the copper of its file, reaches further than
    /// what others keep clear of.
    pub fn strays(&self, had: &Board) -> BTreeSet<ItemId> {
        let parts: Vec<_> = self.parts.iter().collect();
        let stray = parts.into_par_iter().filter(|((id, layer), kept)| {
            let Some(Item::Zone(zone, _)) = id.find(had) else {
                return false;
            };
            let rings = kept.pieces.iter().flat_map(|island| island.piece.rings.iter().cloned());
            let ours = Region { rings: rings.collect() };
            // What gives way to this area stays that much further away than it has to.
            let kept_clear = ours.grown(TOLERANCE, Corner::Cut, TOLERANCE);
            !copper_of(zone, *layer).without(&kept_clear.rings).is_empty()
        });
        stray.map(|((id, _), _)| *id).collect()
    }

    /// Some areas that get new copper, and with them every stray that is beside one of them, as is any that comes in
    /// that way.
    pub fn with_strays(&self, mut areas: Vec<ItemId>, strays: &BTreeSet<ItemId>) -> Vec<ItemId> {
        let reach = reach(&self.rules);
        let is_beside = |a: ItemId, b: ItemId| {
            let (Some(Item::Zone(a, _)), Some(Item::Zone(b, _))) = (a.find(self.board()), b.find(self.board())) else {
                return false;
            };
            let shares_layer = LayerSet(a.layers.0 & b.layers.0) != LayerSet::default();
            shares_layer && a.net != b.net && bounds(a).grown(reach).intersects(&bounds(b))
        };
        let mut left: Vec<ItemId> = strays.iter().copied().filter(|id| !areas.contains(id)).collect();
        let mut next = 0;
        while let Some(&area) = areas.get(next) {
            next += 1;
            let (beside, others) = left.into_iter().partition(|&stray| is_beside(area, stray));
            left = others;
            areas.extend::<Vec<_>>(beside);
        }
        areas.sort();
        areas
    }
}

fn copper_of(zone: &Zone, layer: LayerId) -> Region {
    let fills = zone.fills.iter().filter(|fill| fill.layer == layer);
    Region::union(&turned_out(fills.map(|fill| fill.outline.clone())))
}

fn bounds(zone: &Zone) -> Rect {
    Rect::around(zone.outline.iter().flatten().copied())
}
