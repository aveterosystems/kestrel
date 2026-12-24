//! The order of the work.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Nm, Rect};
use rayon::prelude::*;

use super::islands::{Pieces, pieces_of, region_of, remove_islands};
use super::reuse::Reuse;
use super::waves::waves;
use super::wiring::wirings;
use super::{Filled, Kept, PartId};
use crate::control::{Control, Progress};
use crate::job::Job;
use crate::outline::TOLERANCE;
use crate::pour::{MARGIN, Round, Scene, Site, poured, yielded};
use crate::region::Region;
use crate::settings::AreaId;

type Coppers = HashMap<PartId, Arc<Region>>;

pub(super) fn run(job: &Job, previous: Option<(&Filled, &[Rect])>, control: &Control) -> Option<Filled> {
    let scene = Scene::new(job, control);
    let reach = job.largest + MARGIN + TOLERANCE;
    let layers = job.board.layers.len() as u8;
    let mut sites = Vec::new();
    for area in scene.areas.list.iter().filter(|a| a.is_filled()) {
        let on_board = area.zone.layers.iter().filter(|l| l.0 < layers);
        sites.extend(on_board.map(|layer| Site {
            scene: &scene,
            area,
            layer,
        }));
    }
    let reuse = previous.map_or_else(Reuse::default, |(filled, changed)| {
        Reuse::new(&scene, filled, changed, reach)
    });
    let poured = pour_all(&sites, &reuse, control)?;
    let waves = waves(&sites, reach);
    let first = first_round(&waves, &poured, &reuse, reach, control)?;
    let pieces = settle(&scene, &waves, &poured, &first, reach)?;
    let parts = sites.iter().filter_map(|site| {
        let part = site.part();
        let kept = Kept {
            poured: poured.get(&part)?.clone(),
            first: first.get(&part)?.clone(),
            pieces: pieces.get(&part)?.clone(),
        };
        Some((part, kept))
    });
    let parts = parts.collect();
    let areas = scene.areas.list.iter();
    Some(Filled {
        parts,
        areas: areas
            .map(|a| (a.id, a.zone.clone(), a.pour.clone().into_owned()))
            .collect(),
        outside_fillets: job.settings.outside_fillets,
        edge: scene.edge.clone(),
    })
}

/// The copper of every part as if there were no other areas.
fn pour_all(sites: &[Site], reuse: &Reuse, control: &Control) -> Option<Coppers> {
    let progress = Progress::new(control, sites.len());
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

/// Every part gives way to those before it.
fn first_round(waves: &[Vec<&Site>], poured: &Coppers, reuse: &Reuse, reach: Nm, control: &Control) -> Option<Coppers> {
    let mut first = Coppers::new();
    let mut renewed = HashSet::new();
    for wave in waves {
        let give_way = |site: &&Site| {
            if control.stopped() {
                return None;
            }
            let part = site.part();
            if let Some(kept) = reuse.first(site, &renewed, reach) {
                return Some((part, kept, false));
            }
            let copper_of = |other: AreaId| first.get(&(other, site.layer)).map(|r| &**r);
            let copper = yielded(site, &poured[&part], Round::First, &copper_of);
            Some((part, Arc::new(copper), true))
        };
        let done: Option<Vec<_>> = wave.par_iter().map(give_way).collect();
        for (part, copper, new) in done? {
            if new {
                renewed.insert(part);
            }
            first.insert(part, copper);
        }
    }
    Some(first)
}

/// Removes islands, and lets the areas behind use the room that leaves.
fn settle(scene: &Scene, waves: &[Vec<&Site>], poured: &Coppers, first: &Coppers, reach: Nm) -> Option<Pieces> {
    let wirings = wirings(scene);
    let parts = first
        .par_iter()
        .map(|(part, copper)| (*part, Arc::new(pieces_of(copper))));
    let mut pieces: Pieces = parts.collect();
    if scene.control.stopped() {
        return None;
    }
    let lost = remove_islands(&mut pieces, &scene.areas, &wirings, &|_| true);
    let again = behind(scene, &lost, reach);
    if again.is_empty() {
        return Some(pieces);
    }
    for wave in waves {
        let coppers: HashMap<PartId, Region> = coppers_before(wave, &again, &pieces, reach);
        let give_way = |site: &&&Site| {
            let copper_of = |other: AreaId| coppers.get(&(other, site.layer));
            let copper = yielded(site, &poured[&site.part()], Round::Second, &copper_of);
            (site.part(), Arc::new(pieces_of(&copper)))
        };
        let sites: Vec<_> = wave.iter().filter(|s| again.contains(&s.part())).collect();
        let done: Vec<_> = sites.par_iter().map(give_way).collect();
        pieces.extend(done);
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
    Some(pieces)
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

/// The copper that the parts of a wave give way to, as it is now.
fn coppers_before(wave: &[&Site], again: &HashSet<PartId>, pieces: &Pieces, reach: Nm) -> HashMap<PartId, Region> {
    let mut wanted = HashSet::new();
    for site in wave.iter().filter(|s| again.contains(&s.part())) {
        let near = site
            .scene
            .areas
            .others(site.area, site.layer, site.area.bounds.grown(reach));
        wanted.extend(near.filter(|o| o.goes_before(site.area)).map(|o| (o.id, site.layer)));
    }
    let copper = |part: PartId| Some((part, region_of(pieces.get(&part)?)));
    wanted.into_iter().filter_map(copper).collect()
}
