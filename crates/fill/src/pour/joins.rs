//! Which pads are joined to an area, and how.
//!
//! Ported from `knockoutThermalReliefs` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Nm, Pad, PadJoin, PadKind};

use super::Site;
use crate::items::{Entry, Item, hole_outline, pad_outline, via_outline};
use crate::outline::{Ring, TOLERANCE};
use crate::region::{Locator, Region, turned_out};
use crate::settings::{PadId, PadJoining, Style};

/// A pad or via joined by spokes.
pub(super) struct Spoked<'a> {
    pub entry: &'a Entry<'a>,
    /// From its copper to the copper round it.
    pub gap: Nm,
    /// Of each spoke.
    pub width: Nm,
    /// Of the first spoke.
    pub angle: Option<f64>,
}

/// The pads and vias of an area's own net, and what is cut out round them.
#[derive(Default)]
pub(super) struct Joins<'a> {
    pub spoked: Vec<Spoked<'a>>,
    /// Pads that copper keeps away from as if they were of another net.
    pub apart: Vec<PadId>,
    pub gaps: Vec<Ring>,
}

enum How {
    Apart,
    Solid,
    /// Joined by no copper here, though its net is the same.
    Gap,
    Spokes,
}

/// Whether a pad has lost its ring on a layer where its hole still goes through.
pub(super) fn lost_ring(pad: &Pad, site: &Site) -> bool {
    pad.kind == PadKind::Through && !pad.layers.contains(site.layer)
}

fn how(site: &Site, pad: &Pad, id: PadId, own: &PadJoining) -> How {
    let zone = site.area.zone;
    let middle = || {
        site.scene.job.board.footprints[id.footprint as usize]
            .place
            .apply(pad.at)
    };
    let restored = || site.scene.areas.restores_ring(pad.net, middle(), 0.0, site.layer);
    if !site.area.joins(pad.net) || lost_ring(pad, site) && !zone.teardrop && !restored() {
        return How::Apart;
    }
    let bare = !pad.layers.contains(site.layer) && !lost_ring(pad, site);
    match own.join.unwrap_or(zone.join) {
        _ if zone.teardrop => How::Solid,
        PadJoin::Solid => How::Solid,
        PadJoin::SpokesOnHoles if pad.kind != PadKind::Through => How::Solid,
        PadJoin::None => How::Gap,
        PadJoin::Spokes | PadJoin::SpokesOnHoles if bare => How::Gap,
        PadJoin::Spokes | PadJoin::SpokesOnHoles => How::Spokes,
    }
}

impl<'a> Joins<'a> {
    /// `start` is the copper before anything is cut out of it.
    pub fn new(site: &Site<'a>, items: &[&'a Entry<'a>], start: &Region) -> Self {
        let mut joins = Self::default();
        let copper = Locator::new(&start.rings);
        for &entry in items {
            match entry.item {
                Item::Pad(_, pad, id) => joins.add_pad(site, entry, pad, id, &copper),
                Item::Via(via) => joins.add_via(site, entry, via),
                _ => {}
            }
        }
        joins
    }

    /// The holes of the pads with spokes, which must stay open.
    pub fn pad_holes(&self) -> impl Iterator<Item = Ring> {
        let holes = self.spoked.iter().filter_map(|s| match s.entry.item {
            Item::Pad(footprint, pad, _) => Some(hole_outline(footprint, pad, 0)),
            _ => None,
        });
        holes.flatten()
    }

    fn add_pad(&mut self, site: &Site<'a>, entry: &'a Entry<'a>, pad: &Pad, id: PadId, copper: &Locator) {
        let Item::Pad(footprint, ..) = entry.item else { return };
        let zone = site.area.zone;
        let own = site.scene.job.settings.pads.get(&id).copied().unwrap_or_default();
        let shape = |grow| shape_in_area(pad_outline(footprint, pad, grow), &own);
        match how(site, pad, id, &own) {
            How::Apart => self.apart.push(id),
            // A hatch keeps further away, as from any other net.
            How::Gap if matches!(site.area.pour.style, Style::Hatched(_)) => self.apart.push(id),
            How::Gap if pad.layers.contains(site.layer) => self.gaps.extend(shape(zone.clearance)),
            How::Gap => self.gaps.extend(hole_outline(footprint, pad, zone.clearance)),
            How::Spokes if copper.meets(&pad_outline(footprint, pad, 0)) => {
                let gap = own.gap.unwrap_or(zone.spoke_gap);
                self.gaps.extend(shape(gap));
                // Its own width is never less than the area asks for, and never more than the pad.
                let width = own.spoke_width.map_or(zone.spoke_width, |w| w.max(zone.min_width));
                self.spoked.push(Spoked {
                    entry,
                    gap,
                    width: width.min(pad.size.0).min(pad.size.1),
                    angle: own.spoke_angle,
                });
            }
            How::Spokes | How::Solid => {}
        }
    }

    /// Vias are joined all round, except in a hatch, where the grid might miss them.
    fn add_via(&mut self, site: &Site<'a>, entry: &'a Entry<'a>, via: &ecad_model::Via) {
        let zone = site.area.zone;
        let hatched = matches!(site.area.pour.style, Style::Hatched(_));
        if !hatched || !site.area.joins(via.net) || !via_has_ring(site, via) {
            return;
        }
        self.gaps.extend(via_outline(via, zone.spoke_gap));
        self.spoked.push(Spoked {
            entry,
            gap: zone.spoke_gap,
            width: zone.spoke_width.min(via.size),
            angle: Some(0.0),
        });
    }
}

/// Whether a via has a ring on the layer, or gets one back from the area it stands in.
pub(super) fn via_has_ring(site: &Site, via: &ecad_model::Via) -> bool {
    let reach = (via.drill / 2 + 1) as f64;
    via.pads.contains(site.layer) || site.scene.areas.restores_ring(via.net, via.at, reach, site.layer)
}

/// The hull of a custom pad if that is what copper keeps away from, or else its real shape.
pub(super) fn shape_in_area(rings: Vec<Ring>, own: &PadJoining) -> Vec<Ring> {
    if !own.hull {
        return rings;
    }
    turned_out([hull(rings.into_iter().flatten().collect())])
}

/// The outline of a band round some points, from left to right and back.
fn hull(mut points: Ring) -> Ring {
    points.sort_unstable();
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = ecad_model::Point>| {
        let mut chain = Ring::new();
        for p in points {
            while let [.., a, b] = chain[..] {
                let (u, v) = (b - a, p - b);
                if u.x as i128 * v.y as i128 - u.y as i128 * v.x as i128 > 0 {
                    break;
                }
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let mut ring = half(&mut points.iter().copied());
    ring.extend(half(&mut points.iter().rev().copied()));
    ring
}

/// How far past a gap a spoke's end is looked for, because outlines may stray by that much.
pub(super) const OVERLAP: Nm = TOLERANCE;
