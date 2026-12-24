//! Areas on layers without copper, such as silkscreen. Only cut-out letters and rule areas matter.
//!
//! Ported from `fillNonCopperZone` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use super::knockouts::cut_out_letters;
use super::{Site, hatch};
use crate::outline::{Ring, TOLERANCE};
use crate::region::{Corner, Region};
use ecad_model::PourStyle;

pub(super) fn poured(site: &Site, start: &Region) -> Region {
    let mut holes: Vec<Ring> = cut_out_letters(&site.items(), site.layer);
    let others = site.scene.areas.others(site.area, site.layer, site.area.bounds);
    let kept_out = others.filter(|o| o.keeps_copper_out(site.layer));
    holes.extend(kept_out.flat_map(|o| o.outline.rings.iter().cloned()));
    let mut fill = start.without(&holes);
    let half = site.half_width();
    if let Some(half) = half {
        fill = fill.grown(-half, Corner::Cut, TOLERANCE);
    }
    if let PourStyle::Hatched(hatch) = &site.area.zone.pour.style {
        fill = hatch::hatched(site, hatch, fill, &Region::default());
    }
    half.map_or_else(|| fill.clone(), |half| fill.grown_tidy(half, TOLERANCE))
}
