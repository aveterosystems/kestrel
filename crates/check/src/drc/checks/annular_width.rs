//! The ring of copper that is left around a hole.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_annular_width.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, LayerId, LayerSet, Pad, PadKind, PadShape, Point};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Constraint, Item, ItemId};

use super::super::polygon;
use super::super::scene::is_flashed;
use super::{Check, Finding, Kind, Measured, Scene, item_of, items, never_near, out_of_range};

pub(super) const ANNULAR_WIDTH: Check = Check {
    kinds: &[Kind::AnnularWidth],
    subjects: |scene| {
        items(scene, |_, item| match item {
            Item::Via(_) => true,
            Item::Pad(_, p) => p.kind == PadKind::Through && p.drill.is_some(),
            _ => false,
        })
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let rings = item.layers(scene.board);
        let has_ring = |layer: &LayerId| match item {
            Item::Via(v) => rings.contains(*layer) && (v.pads.contains(*layer) || v.pads.0 & rings.0 == 0),
            Item::Pad(_, p) => is_flashed(p, *layer, scene.copper()),
            _ => false,
        };
        // Where the ring looks the same, the project's own rules alone can ask for another one on some layers.
        let count = match scene.rules.has_custom(Constraint::AnnularWidth) {
            true => usize::MAX,
            false => 1,
        };
        let looks: Vec<LayerSet> = match item {
            Item::Via(v) => v.sizes().map(|(layers, _)| layers).collect(),
            Item::Pad(_, p) => p.looks(scene.copper()).map(|(layers, _)| layers).collect(),
            _ => Vec::new(),
        };
        out.extend(looks.iter().filter_map(|look| {
            let mut layers = look.iter().filter(has_ring).take(count);
            layers.find_map(|layer| check(scene, id, item, layer))
        }));
    },
};

fn check(scene: &Scene, id: ItemId, item: Item, layer: LayerId) -> Option<Finding> {
    let asked = scene.rules.ask(Constraint::AnnularWidth, item, None, Some(layer));
    if asked.min.is_none() && asked.max.is_none() {
        return None;
    }
    let (at, width) = match item {
        Item::Via(v) => (v.at, (v.size_on(layer) / 2 - v.drill / 2) as f64),
        Item::Pad(f, p) => (f.place.apply(p.at), ring(f, p, layer, asked.least() as f64)?),
        _ => return None,
    };
    out_of_range(Kind::AnnularWidth, vec![id], at, &asked, Measured::one(width)).map(|finding| finding.on(layer))
}

/// How wide the ring of a pad is, together with pads of the same number that it lies on.
fn ring(footprint: &Footprint, pad: &Pad, layer: LayerId, wanted: f64) -> Option<f64> {
    let outline = |p: &Pad| Outline::new(shape::pad(&p.on(layer), &footprint.place, 0));
    let hole = shape::hole(pad, &footprint.place)?;
    let own = outline(pad);
    let same = |p: &&Pad| !std::ptr::eq(*p, pad) && !p.number.is_empty() && p.number == pad.number;
    let others = footprint.pads.iter().filter(same).filter(|p| p.layers.contains(layer));
    let others = others.map(|p| (outline(p), shape::hole(p, &footprint.place)));
    let (others, holes): (Vec<_>, Vec<_>) = others.filter(|(o, _)| o.bounds.intersects(&own.bounds)).unzip();
    let holes: Vec<Part> = holes.into_iter().flatten().collect();
    let is_cut = holes.iter().any(|h| h.bounds().intersects(&own.bounds));
    // More copper of the same pad can only make the ring wider, but another hole in it cuts it.
    let alone = plain_ring(&pad.on(layer));
    if alone.is_some_and(|width| !is_cut && (width >= wanted || others.is_empty())) {
        return alone;
    }
    let all = others.iter().flat_map(|o| &o.parts).chain(&own.parts);
    let all = Outline::new(all.cloned().collect());
    Some(distance_to_outside(&hole, &all, &Outline::new(holes)))
}

/// For shapes that are narrowest beside or above the hole. A hole that is wider than the pad there
/// leaves no ring, where KiCad takes how far it sticks out for one.
fn plain_ring(pad: &Pad) -> Option<f64> {
    let is_plain = match pad.shape {
        PadShape::Circle | PadShape::Oval | PadShape::Rect | PadShape::RoundRect { .. } => true,
        PadShape::Chamfered { .. } | PadShape::Trapezoid { .. } | PadShape::Custom { .. } => false,
    };
    let (w, h) = pad.drill.filter(|_| is_plain && pad.offset == Point::ZERO)?;
    let height = if pad.shape == PadShape::Circle {
        pad.size.0
    } else {
        pad.size.1
    };
    let beside = (pad.size.0 - w) as f64 / 2.0;
    Some(beside.min((height - h) as f64 / 2.0).max(0.0))
}

/// How far the wall of a hole is from the nearest place without copper, or in another hole.
fn distance_to_outside(hole: &Part, copper: &Outline, holes: &Outline) -> f64 {
    let bare = Part::new(hole.core.clone(), 0.0);
    let start = match hole.core {
        Core::Point(p) | Core::Line(p, _) => p,
        _ => return 0.0,
    };
    let left = polygon::without(copper, holes);
    if !left.contains(start) {
        return 0.0;
    }
    let sides = left.parts.iter().flat_map(|part| match &part.core {
        Core::Area(area) => area.sides(),
        _ => &[],
    });
    let ways = sides.filter_map(|&(a, b)| bare.nearest(&Part::new(Core::Line(a, b), 0.0), f64::INFINITY));
    let nearest = ways.map(|way| way.distance).fold(f64::INFINITY, f64::min);
    (nearest - hole.radius).max(0.0)
}
