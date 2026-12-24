//! Footprints whose type does not fit their pads, and net ties that join more than they say.
//!
//! Ported from `CheckFootprintAttributes`, `CheckNetTies` and `CheckNetTiePadGroups` in KiCad's
//! `pcbnew/footprint.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Footprint, LayerId, Pad, PadKind, PadUse};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Item, ItemId};

use super::{Check, Finding, Kind, Scene, item_of, items, never_near};

pub(super) const FOOTPRINTS: Check = Check {
    kinds: &[Kind::FootprintType, Kind::Footprint, Kind::Short],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Footprint(_))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id @ ItemId::Footprint(n), Item::Footprint(f))) = item_of(scene, subject) else {
            return;
        };
        if let Some(note) = other_type(scene, f) {
            out.push(Finding::new(Kind::FootprintType, [id], f.place.at).noting(note));
        }
        if f.net_ties.is_empty() {
            return;
        }
        for note in bad_groups(f) {
            out.push(Finding::new(Kind::Footprint, [id], f.place.at).noting(note));
        }
        for layer in scene.copper().iter() {
            joined_pads(scene, n, f, layer, out);
        }
    },
};

/// What a footprint is by its pads, where that is not what it says.
fn other_type(scene: &Scene, f: &Footprint) -> Option<&'static str> {
    let used_as = |p: &Pad| {
        let details = p.src.and_then(|src| scene.rules.settings().pads.get(&src));
        details.map_or(PadUse::Plain, |d| d.used_as)
    };
    let counts = |p: &&Pad| {
        use PadUse::*;
        matches!(used_as(p), Plain | Bga | TestPoint | PressFit)
    };
    let mut pads = f.pads.iter().filter(counts);
    let is_through = pads.clone().any(|p| p.kind == PadKind::Through);
    let is_smd = pads.any(|p| p.kind == PadKind::Smd && p.layers.0 & scene.copper().0 != 0);
    match (f.flags.through_hole, f.flags.smd) {
        (false, true) if is_through => Some("it has through-hole pads"),
        (true, false) if is_smd && !is_through => Some("it has surface pads only"),
        _ => None,
    }
}

fn bad_groups(f: &Footprint) -> Vec<String> {
    let mut seen: Vec<&Arc<str>> = Vec::new();
    let mut notes = Vec::new();
    for number in f.net_ties.iter().flatten() {
        if !f.pads.iter().any(|p| p.number == *number) {
            notes.push(format!("a net tie names pad {number}, which is not there"));
        } else if seen.contains(&number) {
            notes.push(format!("pad {number} is in more than one net tie"));
        }
        seen.push(number);
    }
    notes
}

/// Pads that drawings in the footprint join, though no net tie lists them together.
fn joined_pads(scene: &Scene, n: u32, f: &Footprint, layer: LayerId, out: &mut Vec<Finding>) {
    let shapes = f.shapes.iter().filter(|s| s.layer == layer);
    let mut pieces: Vec<Vec<Outline>> = Vec::new();
    for drawn in shapes.map(|s| scene.rules.outline(Item::Shape(s, Some(f)), layer)) {
        let (near, mut rest): (Vec<_>, Vec<_>) = pieces
            .into_iter()
            .partition(|piece| piece.iter().any(|one| one.touches(&drawn)));
        rest.push(near.into_iter().flatten().chain([drawn]).collect());
        pieces = rest;
    }
    let group = |p: &Pad| f.net_ties.iter().position(|group| group.contains(&p.number));
    for piece in pieces {
        let is_joined = |p: &Pad| {
            let pad = Outline::new(shape::pad(p, &f.place, 0));
            piece.iter().any(|one| one.touches(&pad))
        };
        let mut pads = f.pads.iter().enumerate().filter(|(_, p)| is_joined(p));
        let Some((first, with)) = pads.next() else { continue };
        for (other, p) in pads {
            if group(p).is_none() || group(p) != group(with) {
                let pair = [first, other].map(|at| ItemId::Pad(n, at as u32));
                let at = f.place.apply(p.at);
                out.push(
                    Finding::new(Kind::Short, pair, at)
                        .on(layer)
                        .noting("a drawing joins them"),
                );
            }
        }
    }
}
