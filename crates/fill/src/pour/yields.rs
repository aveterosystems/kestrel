//! An area gives way to those that go before it, and keeps out of rule areas.
//!
//! Ported from `buildDifferentNetZoneClearances`, `subtractHigherPriorityZones` and
//! `refillZoneFromCache` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Nm;

use super::{MARGIN, Site, pruned};
use crate::areas::Area;
use crate::items::Item;
use crate::job::{Ask, Part};
use crate::outline::{Ring, TOLERANCE};
use crate::region::{Corner, Region};
use crate::settings::AreaId;

/// What areas of the same net take away from each other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Round {
    /// All of their outline, so that the order of filling does not matter.
    First,
    /// Only their copper, now that it is known, so that what a removed island left can be used.
    Second,
}

/// The copper that is left of `poured`. `copper_of` gives the copper of areas already filled.
pub(crate) fn yielded<'r>(
    site: &Site,
    poured: &Region,
    round: Round,
    copper_of: &dyn Fn(AreaId) -> Option<&'r Region>,
) -> Region {
    if !site.on_copper() {
        return poured.clone();
    }
    let area = site.area;
    let reach = site.scene.job.largest + MARGIN + TOLERANCE;
    let near = site.scene.areas.others(area, site.layer, area.bounds.grown(reach));
    let (mut others, mut own): (Vec<Ring>, Vec<Ring>) = (Vec::new(), Vec::new());
    let near = near.filter(|o| !o.is_filled() || o.goes_before(area));
    for other in near {
        if other.keeps_copper_out(site.layer) {
            if !area.zone.teardrop {
                others.extend(other.outline.rings.iter().cloned());
            }
        } else if other.is_filled() && !other.has_net_of(area) {
            others.extend(kept_clear(site, other, copper_of(other.id)));
        } else if other.is_filled() && !other.zone.teardrop {
            own.extend(match round {
                Round::First if !outranks(other, area) => Vec::new(),
                Round::First => other.outline.rings.clone(),
                Round::Second => copper_of(other.id).map(|c| c.rings.clone()).unwrap_or_default(),
            });
        }
    }
    let left = poured.without(&Region::union(&others).rings).without(&own);
    if others.is_empty() { left } else { pruned(site, left) }
}

/// Areas of one net and one priority both keep their copper where they overlap.
fn outranks(other: &Area, area: &Area) -> bool {
    other.id.footprint.is_some() || other.zone.priority > area.zone.priority
}

/// The copper of an area of another net, grown by the clearance to it.
fn kept_clear(site: &Site, other: &Area, copper: Option<&Region>) -> Vec<Ring> {
    let ask = Ask {
        area: site.area.zone,
        item: Item::Area(other.zone),
        part: Part::Copper,
        layer: site.layer,
    };
    let gap: Option<Nm> = (site.scene.job.clearance)(&ask);
    let (Some(gap), Some(copper)) = (gap, copper) else {
        return Vec::new();
    };
    copper.grown(gap + MARGIN + TOLERANCE, Corner::Round, TOLERANCE).rings
}
