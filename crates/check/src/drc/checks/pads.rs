//! Pads that cannot be made, or that are hardly what was meant.
//!
//! Ported from `PAD::CheckPad` in KiCad's `pcbnew/pad.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Footprint, LayerKind, LayerSet, Nm, Pad, PadKind, PadShape, PadUse, Rect, Side};
use ecad_rules::Item;
use ecad_rules::shape::{self, Core, Outline, Part};

use super::{Check, Finding, Kind, Scene, item_of, items, never_near, position};

pub(super) const PADS: Check = Check {
    kinds: &[Kind::PadStack, Kind::PadStackInvalid, Kind::PadWithoutHole],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Pad(..))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Pad(footprint, pad))) = item_of(scene, subject) else {
            return;
        };
        let mut say = |kind, note: &str| out.push(Finding::new(kind, [id], position(item)).noting(note));
        if matches!(pad.kind, PadKind::Through | PadKind::Unplated) && hole_size(pad).is_none() {
            say(Kind::PadWithoutHole, "");
        }
        let looks = || pad.looks(LayerSet(u128::MAX));
        if let Some(note) = looks().find_map(|(_, pad)| impossible(scene, footprint, &pad)) {
            say(Kind::PadStackInvalid, note);
        }
        let odd_look = |pad: &Pad| odd_hole(footprint, pad).or_else(|| odd_margins(scene, pad));
        let odd = [
            looks().find_map(|(_, pad)| odd_look(&pad)),
            odd_layers(scene, pad),
            odd_use(pad),
        ];
        if let Some(note) = odd.into_iter().flatten().next() {
            say(Kind::PadStack, note);
        }
    },
};

/// The smallest hole that KiCad can work with.
const LEAST_HOLE: Nm = 4;

fn hole_size(pad: &Pad) -> Option<(Nm, Nm)> {
    pad.drill.filter(|&(w, h)| w > 0 && h > 0)
}

fn impossible(scene: &Scene, footprint: &Footprint, pad: &Pad) -> Option<&'static str> {
    let is_custom = matches!(pad.shape, PadShape::Custom { .. });
    let (w, h) = pad.size;
    let details = pad.src.and_then(|src| scene.rules.settings().pads.get(&src));
    if details.is_some_and(|details| details.has_no_size) {
        return Some("the file gives it a size of nothing or less, and another one is shown");
    }
    if !is_custom && (w <= 0 || (h <= 0 && pad.shape != PadShape::Circle)) {
        return Some("a pad must have a size");
    }
    if hole_size(pad).is_some_and(|(w, h)| w.min(h) <= LEAST_HOLE) {
        return Some("the hole is too small to be one");
    }
    if matches!(pad.kind, PadKind::Smd | PadKind::Edge) && pad.drill.is_some() {
        return Some("a surface pad has a hole");
    }
    match &pad.shape {
        PadShape::RoundRect { ratio } if *ratio < 0.0 => Some("its corners have a negative radius"),
        PadShape::Chamfered { ratio, .. } if *ratio < 0.0 => Some("its corners are cut by less than nothing"),
        PadShape::Trapezoid { delta } if delta.x.abs() > h || delta.y.abs() > w => {
            Some("one side is longer than its size allows")
        }
        PadShape::Custom { .. } if !is_one_piece(shape::pad(pad, &footprint.place, 0)) => {
            Some("its shapes do not make one piece")
        }
        _ => None,
    }
}

/// Whether every part is joined to the first, straight or through others.
fn is_one_piece(parts: Vec<Part>) -> bool {
    let mut apart: Vec<Outline> = parts.into_iter().map(|part| Outline::new(vec![part])).collect();
    let mut joined: Vec<Outline> = apart.pop().into_iter().collect();
    let mut next = 0;
    while let Some(piece) = joined.get(next).cloned() {
        let (near, rest) = apart.into_iter().partition(|other| other.touches(&piece));
        joined.extend::<Vec<Outline>>(near);
        apart = rest;
        next += 1;
    }
    apart.is_empty()
}

fn odd_hole(footprint: &Footprint, pad: &Pad) -> Option<&'static str> {
    let hole = shape::hole(pad, &footprint.place).filter(|_| hole_size(pad).is_some())?;
    let copper = Outline::new(shape::pad(pad, &footprint.place, 0));
    match pad.kind {
        PadKind::Through if copper.parts.iter().all(|part| is_within(part, &hole)) => Some("the hole leaves no copper"),
        PadKind::Unplated if !copper.contains(footprint.place.apply(pad.at)) => Some("the hole is not in the pad"),
        _ => None,
    }
}

/// Holes bulge outwards, so what has all its corners in one is in it as a whole.
fn is_within(part: &Part, hole: &Part) -> bool {
    let corners = match &part.core {
        Core::Point(p) => vec![*p],
        Core::Line(a, b) => vec![*a, *b],
        Core::Arc(arc, _) => arc.flatten(1_000),
        Core::Area(area) => area.rings().concat(),
    };
    let spare = hole.radius - part.radius;
    let hole = Outline::new(vec![Part::new(hole.core.clone(), spare.max(0.0))]);
    spare >= 0.0 && corners.into_iter().all(|p| hole.contains(p))
}

fn odd_margins(scene: &Scene, pad: &Pad) -> Option<&'static str> {
    if pad.clearance.is_some_and(|clearance| clearance < 0) {
        return Some("a negative clearance does nothing");
    }
    let mask = -pad.mask_margin.unwrap_or(0);
    let is_covered = match &pad.shape {
        PadShape::Custom { parts, .. } => parts.iter().any(|s| {
            let parts = shape::drawing(s, &Default::default());
            let bounds = parts.iter().fold(Rect::EMPTY, |all, p| all.union(p.bounds()));
            mask > bounds.max.x - bounds.min.x || mask > bounds.max.y - bounds.min.y
        }),
        _ => mask > pad.size.0 || mask > pad.size.1,
    };
    if mask > 0 && is_covered {
        return Some("the solder mask margin leaves no opening");
    }
    if !pad.layers.iter().any(|l| scene.kind(l) == Some(LayerKind::Paste)) {
        return None;
    }
    let paste = |size: Nm| {
        let share = (size as f64 * pad.paste_ratio.unwrap_or(0.0)).round() as Nm;
        size + pad.paste_margin.unwrap_or(0) + share
    };
    let is_custom = matches!(pad.shape, PadShape::Custom { .. });
    let is_bare = !is_custom && (paste(pad.size.0) <= 0 || paste(pad.size.1) <= 0);
    is_bare.then_some("the solder paste margin leaves no paste")
}

fn odd_layers(scene: &Scene, pad: &Pad) -> Option<&'static str> {
    let on = |wanted: fn(LayerKind) -> bool, side: Side| {
        let mut layers = pad.layers.iter().filter_map(|l| scene.board.layers.get(l.0 as usize));
        layers.any(|l| wanted(l.kind) && l.side == side)
    };
    let copper = |side| on(|kind| matches!(kind, LayerKind::Copper(_)), side);
    let mask = |side| on(|kind| kind == LayerKind::Mask, side);
    let paste = |side| on(|kind| kind == LayerKind::Paste, side);
    let (top, bottom) = (copper(Side::Top), copper(Side::Bottom));
    if pad.kind == PadKind::Through {
        let is_bare = !top && !bottom && pad.drill.is_some();
        return is_bare.then_some("a plated hole has copper on no outer layer");
    }
    if pad.kind == PadKind::Unplated {
        return None;
    }
    if pad.kind == PadKind::Edge && (paste(Side::Top) || paste(Side::Bottom)) {
        return Some("a connector pad has solder paste");
    }
    match (top, bottom) {
        (true, true) => Some("a surface pad has copper on both sides"),
        (true, false) if mask(Side::Bottom) => Some("its copper and its solder mask are on different sides"),
        (false, true) if mask(Side::Top) => Some("its copper and its solder mask are on different sides"),
        (true, false) if paste(Side::Bottom) => Some("its copper and its solder paste are on different sides"),
        (false, true) if paste(Side::Top) => Some("its copper and its solder paste are on different sides"),
        (false, false) if copper(Side::Inner) => Some("a surface pad is on no outer layer"),
        _ => None,
    }
}

fn odd_use(pad: &Pad) -> Option<&'static str> {
    let is_plain = pad.kind == PadKind::Unplated;
    let is_through = pad.kind == PadKind::Through;
    match pad.used_as {
        PadUse::GlobalFiducial | PadUse::LocalFiducial if is_plain => Some("a fiducial is usually plated"),
        PadUse::TestPoint if is_plain => Some("a test point is usually plated"),
        PadUse::Heatsink if is_plain => Some("a heatsink pad is usually plated"),
        PadUse::Castellated if !is_through => Some("a castellated pad usually has a plated hole"),
        PadUse::Bga if pad.kind != PadKind::Smd => Some("a BGA pad is usually a surface pad"),
        PadUse::Mechanical if !is_through => Some("a mechanical pad usually has a plated hole"),
        PadUse::PressFit if !is_through || pad.drill.is_none_or(|(w, h)| w != h) => {
            Some("a press-fit pad usually has a round plated hole")
        }
        _ => None,
    }
}
