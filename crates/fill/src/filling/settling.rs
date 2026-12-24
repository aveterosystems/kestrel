//! What changes once it is known which copper stands alone.
//!
//! Islands go, and the areas behind them are given way to a second time, to use the room that
//! leaves.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::Nm;
use rayon::prelude::*;

use super::islands::{Pieces, pieces_of, region_of, remove_islands};
use super::reuse::Reuse;
use super::steps::Coppers;
use super::wiring::wirings;
use super::{Island, PartId};
use crate::pour::{Round, Scene, Site, yielded};
use crate::region::Region;
use crate::settings::AreaId;

/// The second round of one part, with what it gave way to.
#[derive(Clone, Debug)]
pub(super) struct Second {
    /// The copper of every area near it that goes before, in their order.
    pub before: Vec<Arc<Vec<Island>>>,
    /// Before islands were removed.
    pub pieces: Arc<Vec<Island>>,
}

pub(super) struct Settled {
    pub pieces: Pieces,
    pub seconds: HashMap<PartId, Second>,
}

/// Removes islands, and lets the areas behind use the room that leaves. `None` when it was stopped.
pub(super) fn settle(
    scene: &Scene,
    waves: &[Vec<&Site>],
    poured: &Coppers,
    first: &Coppers,
    reuse: &Reuse,
    reach: Nm,
) -> Option<Settled> {
    let wirings = wirings(scene);
    let parts = first
        .par_iter()
        .map(|(part, copper)| (*part, Arc::new(pieces_of(copper))));
    let mut pieces: Pieces = parts.collect();
    let mut seconds = HashMap::new();
    if scene.control.stopped() {
        return None;
    }
    let lost = remove_islands(&mut pieces, &scene.areas, &wirings, &|_| true);
    let again = behind(scene, &lost, reach);
    for wave in waves {
        let sites: Vec<&Site> = wave.iter().filter(|s| again.contains(&s.part())).copied().collect();
        if sites.is_empty() {
            continue;
        }
        let done = second_round(&sites, poured, &pieces, reuse, reach);
        pieces.extend(done.iter().map(|(part, second)| (*part, second.pieces.clone())));
        seconds.extend(done);
        if scene.control.stopped() {
            return None;
        }
        // The islands go before the next wave, which can then use their room.
        let changed: HashSet<AreaId> = sites.iter().map(|s| s.area.id).collect();
        remove_islands(&mut pieces, &scene.areas, &wirings, &|area| changed.contains(&area));
    }
    // Copper may have been held only by an area that has lost it since.
    let changed: HashSet<AreaId> = again.iter().map(|part| part.0).collect();
    remove_islands(&mut pieces, &scene.areas, &wirings, &|area| changed.contains(&area));
    Some(Settled { pieces, seconds })
}

/// The parts that give way to an area that has lost islands.
fn behind(scene: &Scene, lost: &[AreaId], reach: Nm) -> HashSet<PartId> {
    let mut again = HashSet::new();
    for area in scene.areas.list.iter().filter(|a| lost.contains(&a.id)) {
        for layer in area.zone.layers.iter() {
            let near = scene.areas.others(area, layer, area.bounds.grown(reach));
            let lower = near.filter(|o| o.is_filled() && area.goes_before(o));
            again.extend(lower.map(|o| (o.id, layer)));
        }
    }
    again
}

/// The parts of one wave give way to the copper that is there now.
fn second_round(sites: &[&Site], poured: &Coppers, pieces: &Pieces, reuse: &Reuse, reach: Nm) -> Vec<(PartId, Second)> {
    let give_way = |site: &&Site| {
        let (near, before) = copper_before(site, pieces, reach);
        let part = site.part();
        let done = reuse.second(site, &before).unwrap_or_else(|| {
            let near: HashMap<AreaId, Region> = near.into_iter().zip(before.iter().map(|p| region_of(p))).collect();
            let copper = yielded(site, &poured[&part], Round::Second, &|other| near.get(&other));
            Arc::new(pieces_of(&copper))
        });
        (part, Second { before, pieces: done })
    };
    sites.par_iter().map(give_way).collect()
}

/// The areas a part gives way to, and their copper as it is now.
fn copper_before(site: &Site, pieces: &Pieces, reach: Nm) -> (Vec<AreaId>, Vec<Arc<Vec<Island>>>) {
    let bounds = site.area.bounds.grown(reach);
    let near = site.scene.areas.others(site.area, site.layer, bounds);
    let before = near.filter(|o| o.goes_before(site.area));
    before
        .filter_map(|o| Some((o.id, pieces.get(&(o.id, site.layer))?.clone())))
        .unzip()
}
