//! The order of the work.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::Nm;
use rayon::prelude::*;

use super::reuse::Reuse;
use super::settling::settle;
use super::waves::waves;
use super::{Changed, Filled, Kept, PartId};
use crate::control::{Control, Progress};
use crate::job::Job;
use crate::outline::TOLERANCE;
use crate::pour::{MARGIN, Round, Scene, Site, poured, yielded};
use crate::region::Region;
use crate::settings::AreaId;

pub(super) type Coppers = HashMap<PartId, Arc<Region>>;

pub(super) fn run(job: &Job, previous: Option<(&Filled, &[Changed])>, control: &Control) -> Option<Filled> {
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
    let mut settled = settle(&scene, &waves, &poured, &first, &reuse, reach)?;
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
