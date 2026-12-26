//! What is cut out of an area round everything it is not joined to.
//!
//! Ported from `buildCopperItemClearances` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashSet;

use ecad_model::{Footprint, LayerId, Machining, NetId, Nm, Pad, PadKind, Point, Shape, Side, Text, Track, Via};
use ecad_rules::shape::Core;
use ecad_rules::{Item, ItemId};

use super::joins::{Joins, shape_in_area, via_has_ring};
use super::{MARGIN, Site};
use crate::items::{
    EdgeLine, Entry, drawing_outline, hole_outline, letters, pad_outline, place_of, text_box, track_outline,
    via_hole_outline, via_outline,
};
use crate::outline::{Ring, TOLERANCE, circle};
use crate::region::{Corner, Region, turned_out};

/// Everything cut out round other nets, holes and the board's edge.
pub(super) fn knockouts(site: &Site, items: &[&Entry], joins: &Joins) -> Region {
    let mut cutter = Cutter {
        site,
        apart: joins.apart.iter().copied().collect(),
        rings: Vec::new(),
    };
    for entry in items {
        match entry.item {
            Item::Pad(footprint, pad) => cutter.pad(entry, footprint, pad),
            Item::Track(track) => cutter.track(entry, track),
            Item::Via(via) => cutter.via(entry, via),
            Item::Shape(shape, footprint) => cutter.shape(entry, shape, footprint),
            Item::Text(text, footprint) => cutter.text(entry, text, footprint),
            Item::Footprint(footprint) => cutter.footprint(entry, footprint),
            Item::Zone(..) | Item::ViaHole(_) | Item::PadHole(..) => {}
        }
    }
    Region::union(&cutter.rings)
}

struct Cutter<'a> {
    site: &'a Site<'a>,
    apart: HashSet<ItemId>,
    rings: Vec<Ring>,
}

impl Cutter<'_> {
    /// Cuts out an outline grown by a gap, with the margin on top. Nothing if no gap is asked for.
    fn cut(&mut self, gap: Option<Nm>, outline: impl FnOnce(Nm) -> Vec<Ring>) {
        if let Some(gap) = gap {
            self.rings.extend(outline(gap + MARGIN));
        }
    }

    fn pad(&mut self, entry: &Entry, footprint: &Footprint, pad: &Pad) {
        if !self.apart.contains(&entry.id) {
            return;
        }
        let ring = pad.layers.contains(self.site.layer);
        let plated = pad.kind == PadKind::Through && pad.drill.is_some();
        let gap = match ring || plated {
            true => self.site.gap_to_other_net(entry.item),
            false => self.site.gap_to_any(entry.item),
        };
        if ring {
            let pad = pad.on(self.site.layer);
            self.cut(gap, |gap| {
                shape_in_area(pad_outline(footprint, &pad, gap), &pad.joining)
            });
        }
        if pad.drill.is_some() {
            // A hole without copper in it is only as far away as a hole has to be.
            let gap = match pad.kind {
                PadKind::Unplated => self.site.gap_to_any(entry.item),
                _ => gap,
            };
            let gap = gap.max(self.site.gap_to_hole_of_other_net(entry.item));
            self.cut(gap, |gap| hole_outline(footprint, pad, gap));
            self.milled(footprint.place.apply(pad.at), &pad.machining, gap);
        }
    }

    fn track(&mut self, entry: &Entry, track: &Track) {
        let gap = match self.site.area.joins(track.net) {
            true => self.site.gap_to_any(entry.item),
            false => self.site.gap_to_other_net(entry.item),
        };
        self.cut(gap.filter(|&gap| gap > 0), |gap| track_outline(track, gap));
    }

    fn via(&mut self, entry: &Entry, via: &Via) {
        let (site, item) = (self.site, entry.item);
        let (copper, hole) = match site.area.joins(via.net) && via_has_ring(site, via) {
            true => (site.gap_to_any(item), site.gap_to_any_hole(item)),
            false => (site.gap_to_other_net(item), site.gap_to_hole_of_other_net(item)),
        };
        let wanted = |gap: Option<Nm>| gap.filter(|&gap| gap > 0);
        if via.pads.contains(site.layer) {
            self.cut(wanted(copper), |gap| via_outline(via, site.layer, gap));
        }
        let gap = wanted(copper.max(hole));
        self.cut(gap, |gap| via_hole_outline(via, gap));
        self.milled(via.at, &via.machining, gap);
    }

    /// The wider hole that machining makes keeps the distance of the one under it.
    fn milled(&mut self, at: Point, machining: &Option<Box<Machining>>, gap: Option<Nm>) {
        let board = self.site.scene.rules.board();
        if let Some(width) = board.milled(machining.as_deref(), self.site.layer) {
            let gap = Some(gap.unwrap_or(0).max(0));
            self.cut(gap, |gap| turned_out([circle(at, (width / 2 + gap) as f64, 0)]));
        }
    }

    fn shape(&mut self, entry: &Entry, shape: &Shape, footprint: Option<&Footprint>) {
        let (site, item) = (self.site, entry.item);
        let net = site.area.zone.net;
        let gap = match entry.edge {
            Some(_) => site.gap_to_edge(item),
            None if site.area.joins(shape.net) => site.gap_to_any(item),
            // Copper that ties the area's net to another on purpose.
            None if net != NetId::NONE && site.scene.rules.is_tied(item, net) => None,
            None => site.gap_to_other_net(item),
        };
        let thin = entry.edge == Some(EdgeLine::Cut);
        self.cut(gap, |gap| drawing_outline(shape, &place_of(footprint), gap, thin));
    }

    fn text(&mut self, entry: &Entry, text: &Text, footprint: Option<&Footprint>) {
        if text.knockout {
            self.rings.extend(letters(text, &entry.strokes, footprint));
        } else {
            let gap = self.site.gap_to_other_net(entry.item);
            self.cut(gap, |gap| text_box(text, &entry.strokes, footprint, gap));
        }
    }

    /// The space of a whole footprint, where a rule keeps areas out of it. As in KiCad, that on the
    /// top counts for the inner layers too.
    fn footprint(&mut self, entry: &Entry, footprint: &Footprint) {
        let site = self.site;
        let courtyards = site.scene.rules.courtyards(footprint);
        let bottom = site.scene.rules.board().copper().last();
        let side = match Some(site.layer) == bottom {
            true => Side::Bottom,
            false => Side::Top,
        };
        let Some(outline) = courtyards.on(side) else { return };
        let areas = outline.parts.iter().filter_map(|part| match &part.core {
            Core::Area(area) => Some(area.rings().to_vec()),
            _ => None,
        });
        let space = Region::alternating(&areas.flatten().collect::<Vec<Ring>>());
        self.cut(site.gap_to_any(entry.item), |gap| {
            space.grown(gap, Corner::Round, TOLERANCE).rings
        });
    }
}

/// The letters cut out of an area on a layer without copper.
pub(super) fn cut_out_letters(items: &[&Entry], layer: LayerId) -> Vec<Ring> {
    let rings = items.iter().filter_map(|entry| match entry.item {
        Item::Text(text, footprint) if text.knockout && text.layer == layer => {
            Some(letters(text, &entry.strokes, footprint))
        }
        _ => None,
    });
    rings.flatten().collect()
}
