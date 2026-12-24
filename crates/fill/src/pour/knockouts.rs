//! What is cut out of an area round everything it is not joined to.
//!
//! Ported from `buildCopperItemClearances` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::{Footprint, LayerId, Nm, Pad, PadKind, Rect, Shape, Text, Track, Via};

use super::joins::{Joins, shape_in_area, via_has_ring};
use super::{MARGIN, Site};
use crate::items::{
    EdgeLine, Entry, Item, drawing_outline, hole_outline, letters, pad_outline, place_of, text_box, track_outline,
    via_hole_outline, via_outline,
};
use crate::job::{Ask, Part};
use crate::outline::Ring;
use crate::region::Region;
use crate::settings::PadId;

/// Everything cut out round other nets, holes and the board's edge.
pub(super) fn knockouts(site: &Site, items: &[&Entry], joins: &Joins) -> Region {
    let mut cutter = Cutter {
        site,
        apart: joins.apart.iter().copied().collect(),
        rings: Vec::new(),
    };
    for entry in items {
        match entry.item {
            Item::Pad(footprint, pad, id) => cutter.pad(entry, footprint, pad, id),
            Item::Track(track) => cutter.track(entry, track),
            Item::Via(via) => cutter.via(entry, via),
            Item::Shape(footprint, shape) => cutter.shape(entry, footprint, shape),
            Item::Text(footprint, text) => cutter.text(entry, footprint, text),
            Item::Area(_) => {}
        }
    }
    Region::union(&cutter.rings)
}

struct Cutter<'a> {
    site: &'a Site<'a>,
    apart: HashSet<PadId>,
    rings: Vec<Ring>,
}

impl Cutter<'_> {
    /// The clearance the rules ask for, with the margin on top.
    fn gap(&self, entry: &Entry, part: Part) -> Option<Nm> {
        let ask = Ask {
            area: self.site.area.zone,
            item: entry.item,
            part,
            layer: self.site.layer,
        };
        (self.site.scene.job.clearance)(&ask).map(|gap| gap + MARGIN)
    }

    fn pad(&mut self, entry: &Entry, footprint: &Footprint, pad: &Pad, id: PadId) {
        if !self.apart.contains(&id) {
            return;
        }
        let ring = pad.layers.contains(self.site.layer);
        let plated = pad.kind == PadKind::Through && pad.drill.is_some();
        let copper = (ring || plated).then(|| self.gap(entry, Part::Copper)).flatten();
        if let Some(gap) = copper.filter(|_| ring) {
            let own = self.site.scene.job.settings.pads.get(&id).copied().unwrap_or_default();
            self.rings.extend(shape_in_area(pad_outline(footprint, pad, gap), &own));
        }
        if pad.drill.is_some() {
            let hole = self.gap(entry, Part::Hole);
            // A hole without copper in it is only as far away as a hole has to be.
            let gap = if plated { copper.max(hole) } else { hole };
            self.rings
                .extend(gap.into_iter().flat_map(|gap| hole_outline(footprint, pad, gap)));
        }
    }

    fn track(&mut self, entry: &Entry, track: &Track) {
        if self.site.area.joins(track.net) {
            return;
        }
        let gap = self.gap(entry, Part::Copper);
        self.rings
            .extend(gap.into_iter().flat_map(|gap| track_outline(track, gap)));
    }

    fn via(&mut self, entry: &Entry, via: &Via) {
        if self.site.area.joins(via.net) && via_has_ring(self.site, via) {
            return;
        }
        let copper = self.gap(entry, Part::Copper);
        if via.pads.contains(self.site.layer) {
            self.rings
                .extend(copper.into_iter().flat_map(|gap| via_outline(via, gap)));
        }
        let gap = copper.max(self.gap(entry, Part::Hole));
        self.rings
            .extend(gap.into_iter().flat_map(|gap| via_hole_outline(via, gap)));
    }

    fn shape(&mut self, entry: &Entry, footprint: Option<&Footprint>, shape: &Shape) {
        let part = if entry.edge.is_some() { Part::Edge } else { Part::Copper };
        if part == Part::Copper {
            let ties = || footprint.is_some_and(|f| self.is_net_tie(entry, f, shape));
            if self.site.area.joins(shape.net) || ties() {
                return;
            }
        }
        let thin = entry.edge == Some(EdgeLine::Cut);
        let Some(gap) = self.gap(entry, part) else { return };
        self.rings
            .extend(drawing_outline(shape, &place_of(footprint), gap, thin));
    }

    /// Whether a shape is the copper that ties this area's net to another on purpose.
    fn is_net_tie(&self, entry: &Entry, footprint: &Footprint, shape: &Shape) -> bool {
        if footprint.net_ties.is_empty() {
            return false;
        }
        let area = self.site.area;
        let own: Vec<&Pad> = footprint.pads.iter().filter(|p| area.joins(p.net)).collect();
        let tied = |pad: &&Pad| {
            let groups = footprint.net_ties.iter().filter(|g| g.contains(&pad.number));
            let mut groups = groups.filter(|g| own.iter().any(|p| g.contains(&p.number)));
            own.iter().any(|p| std::ptr::eq(*p, *pad)) || groups.next().is_some()
        };
        let drawn = Region::union(&drawing_outline(shape, &footprint.place, 0, false));
        let pads = footprint.pads.iter().filter(|p| p.layers.contains(self.site.layer));
        pads.filter(tied).any(|pad| {
            let rings = pad_outline(footprint, pad, 0);
            Rect::around(rings.iter().flatten().copied()).intersects(&entry.bounds)
                && !drawn.within(&Region::union(&rings)).is_empty()
        })
    }

    fn text(&mut self, entry: &Entry, footprint: Option<&Footprint>, text: &Text) {
        if text.knockout {
            self.rings.extend(letters(text, &entry.strokes, footprint));
        } else if let Some(gap) = self.gap(entry, Part::Copper) {
            self.rings.extend(text_box(text, &entry.strokes, footprint, gap));
        }
    }
}

/// The letters cut out of an area on a layer without copper.
pub(super) fn cut_out_letters(items: &[&Entry], layer: LayerId) -> Vec<Ring> {
    let rings = items.iter().filter_map(|entry| match entry.item {
        Item::Text(footprint, text) if text.knockout && text.layer == layer => {
            Some(letters(text, &entry.strokes, footprint))
        }
        _ => None,
    });
    rings.flatten().collect()
}
