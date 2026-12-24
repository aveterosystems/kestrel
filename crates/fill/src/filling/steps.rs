//! The order of the work.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ecad_model::LayerId;
use ecad_rules::{Change, ItemId, Rules};
use rayon::prelude::*;

use super::reuse::Reuse;
use super::settling::settle;
use super::waves::waves;
use super::{Filled, Kept, PartId};
use crate::control::{Control, Progress};
use crate::pour::{Round, Scene, Site, poured, yielded};
use crate::region::Region;

pub(super) type Coppers = HashMap<PartId, Arc<Region>>;

pub(super) fn run(rules: Arc<Rules>, previous: Option<(&Filled, &Change)>, control: &Control) -> Option<Filled> {
    let scene = Scene::new(&rules, control);
    let layers = rules.board().layers.len() as u8;
    let mut sites = Vec::new();
    for area in scene.areas.list.iter().filter(|a| a.is_filled()) {
        let on_board = area.zone.layers.iter().filter(|l| l.0 < layers);
        sites.extend(on_board.map(|layer| Site {
            scene: &scene,
            area,
            layer,
        }));
    }
    let reuse = previous.map_or_else(Reuse::default, |(filled, change)| Reuse::new(&scene, filled, change));
    // One step to pour a part and one to let it give way. What is settled after that is not counted.
    let progress = Progress::new(control, 2 * sites.len());
    let poured = pour_all(&sites, &reuse, &progress)?;
    let waves = waves(&sites);
    let first = first_round(&waves, &poured, &reuse, &progress)?;
    let mut settled = settle(&scene, &waves, &poured, &first, &reuse)?;
    let parts = sites.iter().filter_map(|site| {
        let part = site.part();
        let kept = Kept {
            poured: poured.get(&part)?.clone(),
            first: first.get(&part)?.clone(),
            second: settled.seconds.remove(&part),
            pieces: settled.pieces.remove(&part)?,
        };
        Some((part, kept))
    });
    let parts = parts.collect();
    Some(Filled { parts, rules })
}

/// The copper of every part as if there were no other areas.
fn pour_all(sites: &[Site], reuse: &Reuse, progress: &Progress) -> Option<Coppers> {
    let mut order: Vec<&Site> = sites.iter().collect();
    // The largest first, so that no thread is left alone with one at the end.
    let size = |s: &&Site| s.area.bounds.max - s.area.bounds.min;
    order.sort_by_key(|s| std::cmp::Reverse(size(s).x as i128 * size(s).y as i128));
    let pour = |site: &&Site| {
        let copper = match reuse.poured(site) {
            Some(kept) => kept,
            None => Arc::new(poured(site)?),
        };
        progress.step();
        Some((site.part(), copper))
    };
    order.par_iter().with_max_len(1).map(pour).collect()
}

/// Every part gives way to those before it. Layers do not wait for each other.
fn first_round(waves: &[Vec<&Site>], poured: &Coppers, reuse: &Reuse, progress: &Progress) -> Option<Coppers> {
    let layers: BTreeSet<LayerId> = poured.keys().map(|part| part.1).collect();
    let on_layer = |layer| {
        let mut first = Coppers::new();
        let mut renewed = HashSet::new();
        for wave in waves {
            let sites: Vec<&Site> = wave.iter().filter(|s| s.layer == layer).copied().collect();
            for (part, copper, new) in give_way(&sites, poured, &first, &renewed, reuse)? {
                if new {
                    renewed.insert(part);
                }
                first.insert(part, copper);
                progress.step();
            }
        }
        Some(first)
    };
    let done: Option<Vec<Coppers>> = layers.into_par_iter().map(on_layer).collect();
    Some(done?.into_iter().flatten().collect())
}

/// What is left of each part of a wave, and whether that is new since the last fill.
fn give_way(
    sites: &[&Site],
    poured: &Coppers,
    first: &Coppers,
    renewed: &HashSet<PartId>,
    reuse: &Reuse,
) -> Option<Vec<(PartId, Arc<Region>, bool)>> {
    let left = |site: &&Site| {
        if site.scene.control.stopped() {
            return None;
        }
        let part = site.part();
        if let Some(kept) = reuse.first(site, renewed) {
            return Some((part, kept, false));
        }
        let copper_of = |other: ItemId| first.get(&(other, site.layer)).map(|r| &**r);
        let copper = yielded(site, &poured[&part], Round::First, &copper_of);
        Some((part, Arc::new(copper), true))
    };
    sites.par_iter().map(left).collect()
}
