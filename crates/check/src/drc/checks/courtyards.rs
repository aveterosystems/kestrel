//! Footprints that are too close to each other, and courtyards that are missing or badly drawn.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_courtyard_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerId, PadKind, PadUse, Side};
use ecad_rules::shape::{self, Outline, RingFaultKind};
use ecad_rules::{Constraint, Item, ItemId};

use super::super::scene::Entry;
use super::{Check, Finding, Kind, Limit, Scene, Subject, item_of, items, never_near, position};

pub(super) const DRAWN: Check = Check {
    kinds: &[Kind::MissingCourtyard, Kind::MalformedCourtyard],
    subjects: footprints,
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Footprint(f))) = item_of(scene, subject) else {
            return;
        };
        let courtyards = scene.rules.courtyards(f);
        for fault in &courtyards.faults {
            let note = match fault.kind {
                RingFaultKind::Open => "not closed",
                RingFaultKind::Crossing => "crosses itself",
            };
            out.push(Finding::new(Kind::MalformedCourtyard, [id], fault.at).noting(note));
        }
        let details = f.src.and_then(|src| scene.rules.settings().footprints.get(&src));
        let needs_none = details.is_some_and(|d| d.no_courtyard);
        if courtyards.is_empty() && courtyards.faults.is_empty() && !needs_none {
            out.push(Finding::new(Kind::MissingCourtyard, [id], f.place.at));
        }
    },
};

pub(super) const OVERLAPS: Check = Check {
    kinds: &[Kind::CourtyardsOverlap],
    subjects: footprints,
    reach: |scene| scene.rules.largest(Constraint::CourtyardClearance),
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        for (side, index) in scene.courtyards.iter().enumerate() {
            let Some(own) = index.of(id) else { continue };
            for Entry { id: other, outline } in index.near(&own.bounds, (OVERLAPS.reach)(scene)) {
                // The first of the two in the board's lists looks at both.
                let Some(with) = scene.item(*other).filter(|_| *other > id) else {
                    continue;
                };
                let asked = scene
                    .rules
                    .ask(Constraint::CourtyardClearance, item, Some(with), layer(scene, side));
                if asked.least() < 0 || out.iter().any(|f| f.items.contains(other)) {
                    continue;
                }
                if let Some(near) = own.nearest(outline, asked.least().max(1) as f64) {
                    let finding = Finding::new(Kind::CourtyardsOverlap, [id, *other], near.from).because(&asked);
                    out.push(finding.measured(Limit::AtLeast(asked.least()), near.distance));
                }
            }
        }
    },
};

/// Something goes through the hole of a pad, and it may not meet another part. That is not so for
/// vias.
pub(super) const HOLES: Check = Check {
    kinds: &[Kind::PlatedHoleInCourtyard, Kind::PlainHoleInCourtyard],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Pad(_, p) if p.drill.is_some())),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item @ Item::Pad(own, pad))) = item_of(scene, subject) else {
            return;
        };
        let kind = match pad.kind {
            PadKind::Through => Kind::PlatedHoleInCourtyard,
            PadKind::Unplated => Kind::PlainHoleInCourtyard,
            PadKind::Smd | PadKind::Edge => return,
        };
        let details = pad.src.and_then(|src| scene.rules.settings().pads.get(&src));
        if details.is_some_and(|d| d.used_as == PadUse::Heatsink) {
            return;
        }
        let hole = Outline::new(shape::hole(pad, &own.place).into_iter().collect());
        for (side, index) in scene.courtyards.iter().enumerate() {
            for Entry { id: other, outline } in index.near(&hole.bounds, 0) {
                let is_known = out.iter().any(|f| f.items.contains(other));
                if other.footprint() == id.footprint() || is_known || !outline.touches(&hole) {
                    continue;
                }
                let Some(with) = scene.item(*other) else { continue };
                let whole = Item::Footprint(own);
                let ask = |a, b| {
                    scene
                        .rules
                        .ask(Constraint::CourtyardClearance, a, Some(b), layer(scene, side))
                };
                if ask(whole, with).least() >= 0 || ask(with, whole).least() >= 0 {
                    out.push(Finding::new(kind, [id, *other], position(item)));
                }
            }
        }
    },
};

fn footprints(scene: &Scene) -> Vec<Subject> {
    let count = scene.board.footprints.len() as u32;
    (0..count).map(|n| Subject::Item(ItemId::Footprint(n))).collect()
}

/// Rules for courtyards are asked about the outer copper of their side.
fn layer(scene: &Scene, side: usize) -> Option<LayerId> {
    match [Side::Top, Side::Bottom][side] {
        Side::Bottom => scene.board.copper().last(),
        _ => scene.board.copper().next(),
    }
}
