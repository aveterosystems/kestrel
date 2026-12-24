//! The ring of copper that is left around a hole.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_annular_width.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, LayerId, Pad, PadKind, PadShape, Point};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Constraint, Item};

use super::{Check, Kind, Measured, item_of, items, never_near, out_of_range};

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
        let ask = |layer| scene.rules.ask(Constraint::AnnularWidth, item, None, layer);
        let finding = match item {
            Item::Via(v) => {
                let found = Measured::one((v.size / 2 - v.drill / 2) as f64);
                out_of_range(Kind::AnnularWidth, vec![id], v.at, &ask(Some(v.span.0)), found)
            }
            Item::Pad(f, p) => {
                let layer = scene.board.copper().next();
                let asked = ask(layer);
                if asked.min.is_none() && asked.max.is_none() {
                    return;
                }
                let width = layer.and_then(|layer| ring(f, p, layer, asked.least() as f64));
                let at = f.place.apply(p.at);
                width.and_then(|w| out_of_range(Kind::AnnularWidth, vec![id], at, &asked, Measured::one(w)))
            }
            _ => None,
        };
        out.extend(finding);
    },
};

/// How wide the ring of a pad is, together with pads of the same number that it lies on.
fn ring(footprint: &Footprint, pad: &Pad, layer: LayerId, wanted: f64) -> Option<f64> {
    let outline = |p: &Pad| Outline::new(shape::pad(p, &footprint.place, 0));
    let hole = shape::hole(pad, &footprint.place)?;
    let own = outline(pad);
    let same = |p: &&Pad| !std::ptr::eq(*p, pad) && !p.number.is_empty() && p.number == pad.number;
    let others = footprint.pads.iter().filter(same).filter(|p| p.layers.contains(layer));
    let others = others.map(|p| (outline(p), shape::hole(p, &footprint.place)));
    let (others, holes): (Vec<_>, Vec<_>) = others.filter(|(o, _)| o.bounds.intersects(&own.bounds)).unzip();
    let holes: Vec<Part> = holes.into_iter().flatten().collect();
    let is_cut = holes.iter().any(|h| h.bounds().intersects(&own.bounds));
    // More copper of the same pad can only make the ring wider, but another hole in it cuts it.
    let alone = plain_ring(pad);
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
        PadShape::Chamfered { ratio, .. } => ratio <= 0.30,
        PadShape::Trapezoid { .. } | PadShape::Custom { .. } => false,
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

/// How many directions around a hole are looked at.
const DIRECTIONS: usize = 360;

/// How far the wall of a hole is from the nearest place without copper, or in another hole.
// shortcut: found in steps of a degree, so a gap that is narrower than that can be missed; cut the
// outlines up exactly if one ever is.
fn distance_to_outside(hole: &Part, copper: &Outline, holes: &Outline) -> f64 {
    let is_copper = |p: Point| copper.contains(p) && !holes.contains(p);
    let (a, b) = match hole.core {
        Core::Line(a, b) => (a, b),
        Core::Point(p) => (p, p),
        _ => return 0.0,
    };
    let along = ((b.y - a.y) as f64).atan2((b.x - a.x) as f64);
    let most = copper.bounds;
    let far = Point::distance(most.min, most.max);
    let ways = (0..DIRECTIONS).map(|n| {
        let turn = std::f64::consts::TAU * n as f64 / DIRECTIONS as f64;
        // Half of the way round belongs to each end of a slot.
        let from = if turn.cos() >= 0.0 { b } else { a };
        let (sin, cos) = (turn + along).sin_cos();
        let at = |r: f64| Point::new(from.x + (r * cos).round() as i64, from.y + (r * sin).round() as i64);
        if !is_copper(at(hole.radius)) {
            return 0.0;
        }
        // The first way out, looked for in steps and then between two of them.
        let step = (far / 400.0).max(1.0);
        let mut inside = hole.radius;
        while inside < far && is_copper(at(inside + step)) {
            inside += step;
        }
        let mut outside = inside + step;
        while outside - inside > 1.0 {
            let middle = (inside + outside) / 2.0;
            match is_copper(at(middle)) {
                true => inside = middle,
                false => outside = middle,
            }
        }
        inside - hole.radius
    });
    ways.fold(f64::INFINITY, f64::min)
}
