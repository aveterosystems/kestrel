//! What is still good from the fill before.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{LayerSet, Rect};
use ecad_rules::{Change, Item, ItemId, Rules};

use super::{Filled, Island, Kept, PartId};
use crate::items::Nearby;
use crate::pour::{Scene, Site};
use crate::region::Region;

/// The parts of the last fill that an edit has not touched, under the names their areas have now.
#[derive(Default)]
pub(super) struct Reuse<'a> {
    kept: HashMap<PartId, &'a Kept>,
}

impl<'a> Reuse<'a> {
    /// `change` is from the board of the last fill to that of this one.
    pub fn new(scene: &Scene, previous: &'a Filled, change: &Change) -> Self {
        let changed = places(&previous.rules, scene.rules, change);
        let areas = scene.areas.list.iter();
        let touched = areas.map(|area| {
            let bounds = area.bounds.grown(scene.reach);
            let near = changed.iter().filter(|(place, _)| place.intersects(&bounds));
            (area.id, LayerSet(near.fold(0, |all, (_, layers)| all | layers.0)))
        });
        let touched: HashMap<ItemId, LayerSet> = touched.collect();
        let kept = previous.parts.iter().filter_map(|(&(before, layer), part)| {
            let now = change.now(before)?;
            let is_touched = touched.get(&now)?.contains(layer);
            (!is_touched).then_some(((now, layer), part))
        });
        Self { kept: kept.collect() }
    }

    pub fn poured(&self, site: &Site) -> Option<Arc<Region>> {
        self.kept.get(&site.part()).map(|k| k.poured.clone())
    }

    /// The copper after giving way, if nothing this part gives way to is in `renewed`.
    pub fn first(&self, site: &Site, renewed: &HashSet<PartId>) -> Option<Arc<Region>> {
        let kept = self.kept.get(&site.part())?;
        let mut before = site.others().filter(|o| o.goes_before(site.area));
        let stale = before.any(|o| renewed.contains(&(o.id, site.layer)));
        (!stale).then(|| kept.first.clone())
    }

    /// The copper after giving way again, if this part gave way to just the same copper.
    pub fn second(&self, site: &Site, before: &[Arc<Vec<Island>>]) -> Option<Arc<Vec<Island>>> {
        let second = self.kept.get(&site.part())?.second.as_ref()?;
        (second.before == before).then(|| second.pieces.clone())
    }
}

/// Where something is not as it was, on which layers. The copper of the areas does not count.
fn places(old: &Rules, new: &Rules, change: &Change) -> Vec<(Rect, LayerSet)> {
    let is_area = |id: &ItemId| matches!(id, ItemId::Zone(_) | ItemId::FootprintZone(..));
    let areas = change.went.iter().filter(|id| is_area(id));
    let filled_again: HashSet<ItemId> = areas.filter_map(|&id| change.now(id)).collect();
    let went = change
        .went
        .iter()
        .filter(|id| !is_area(id) || change.now(**id).is_none());
    let came = change.came.iter().filter(|id| !filled_again.contains(id));
    let went = went.filter_map(|&id| place(old, id));
    went.chain(came.filter_map(|&id| place(new, id))).collect()
}

fn place(rules: &Rules, id: ItemId) -> Option<(Rect, LayerSet)> {
    match id.find(rules.board())? {
        // Pads lose or get back their rings on more layers than an area's own.
        Item::Zone(zone, _) => Some((
            Rect::around(zone.outline.iter().flatten().copied()),
            LayerSet(u128::MAX),
        )),
        _ => Nearby::place(rules, id),
    }
}
