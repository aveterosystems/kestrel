//! What is still good from the fill before.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{LayerSet, Nm, Rect, Zone};

use super::{Changed, Filled, Island, Kept, PartId};
use crate::areas::Area;
use crate::pour::{Scene, Site};
use crate::region::Region;
use crate::settings::AreaId;

/// The parts of the last fill that an edit has not touched, under the names their areas have now.
#[derive(Default)]
pub(super) struct Reuse<'a> {
    kept: HashMap<PartId, &'a Kept>,
}

/// Whether two areas ask for the same copper. Their old copper and their place in the file do not
/// matter.
fn same(a: &Zone, b: &Zone) -> bool {
    let bare = |z: &Zone| Zone {
        name: None,
        layers: z.layers,
        outline: Vec::new(),
        fills: Vec::new(),
        locked: false,
        src: None,
        ..*z
    };
    a.outline == b.outline && bare(a) == bare(b)
}

impl<'a> Reuse<'a> {
    pub fn new(scene: &Scene, previous: &'a Filled, changed: &[Changed], reach: Nm) -> Self {
        let mut changed = changed.to_vec();
        let Some(matched) = matched(scene, previous, &mut changed) else {
            return Self::default();
        };
        match (&scene.edge, &previous.edge) {
            (Some(now), Some(before)) if now != before => {
                changed.push(on_every_layer(now.without(&before.rings).bounds()));
                changed.push(on_every_layer(before.without(&now.rings).bounds()));
            }
            (None, None) | (Some(_), Some(_)) => {}
            // With an edge that opens or closes, every area has another shape.
            _ => return Self::default(),
        }
        let mut kept = HashMap::new();
        for area in &scene.areas.list {
            let Some(&before) = matched.get(&area.id) else { continue };
            let bounds = area.bounds.grown(reach);
            let near = changed.iter().filter(|c| c.bounds.intersects(&bounds));
            let touched = LayerSet(near.fold(0, |all, c| all | c.layers.0));
            for layer in area.zone.layers.iter().filter(|&l| !touched.contains(l)) {
                if let Some(part) = previous.parts.get(&(before, layer)) {
                    kept.insert((area.id, layer), part);
                }
            }
        }
        Self { kept }
    }

    pub fn poured(&self, site: &Site) -> Option<Arc<Region>> {
        self.kept.get(&site.part()).map(|k| k.poured.clone())
    }

    /// The copper after giving way, if nothing this part gives way to is in `renewed`.
    pub fn first(&self, site: &Site, renewed: &HashSet<PartId>, reach: Nm) -> Option<Arc<Region>> {
        let kept = self.kept.get(&site.part())?;
        let near = site
            .scene
            .areas
            .others(site.area, site.layer, site.area.bounds.grown(reach));
        let mut before = near.filter(|o| o.goes_before(site.area));
        let stale = before.any(|o| renewed.contains(&(o.id, site.layer)));
        (!stale).then(|| kept.first.clone())
    }

    /// The copper after giving way again, if this part gave way to just the same copper.
    pub fn second(&self, site: &Site, before: &[Arc<Vec<Island>>]) -> Option<Arc<Vec<Island>>> {
        let second = self.kept.get(&site.part())?.second.as_ref()?;
        (second.before == before).then(|| second.pieces.clone())
    }
}

/// Pads lose or get back their rings, and the edge is the same, on more layers than an area's own.
fn on_every_layer(bounds: Rect) -> Changed {
    Changed {
        bounds,
        layers: LayerSet(u128::MAX),
    }
}

/// Which area each one was before. Areas that are new, gone or different count as changes.
///
/// `None` when they stand in another order, because that settles which goes first.
fn matched(scene: &Scene, previous: &Filled, changed: &mut Vec<Changed>) -> Option<HashMap<AreaId, AreaId>> {
    let settings = scene.job.settings;
    if settings.outside_fillets != previous.outside_fillets {
        return None;
    }
    let mut left: Vec<Option<&(AreaId, Zone, crate::settings::Pour)>> = previous.areas.iter().map(Some).collect();
    let mut found = HashMap::new();
    let mut last = None;
    let equal = |area: &Area, before: &(AreaId, Zone, crate::settings::Pour)| {
        same(area.zone, &before.1) && *area.pour == before.2
    };
    for area in &scene.areas.list {
        let place = left.iter().position(|b| b.is_some_and(|b| equal(area, b)));
        let Some((place, before)) = place.and_then(|n| Some((n, left[n].take()?))) else {
            changed.push(on_every_layer(area.bounds));
            continue;
        };
        if last.is_some_and(|last| place < last) {
            return None;
        }
        last = Some(place);
        found.insert(area.id, before.0);
    }
    let gone = left.into_iter().flatten();
    changed.extend(gone.map(|(_, zone, _)| on_every_layer(Rect::around(zone.outline.iter().flatten().copied()))));
    Some(found)
}
