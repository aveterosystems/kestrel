//! Drilled holes that are too close, which breaks drills.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_hole_to_hole.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Point, ViaKind};
use ecad_rules::{Constraint, Item, ItemId};

use super::{Check, Finding, Kind, Limit, Scene, TOLERANCE, item_of, items, too_near};

pub(super) const HOLE_TO_HOLE: Check = Check {
    kinds: &[Kind::HoleToHole, Kind::HolesOnHoles],
    subjects: |scene| items(scene, |_, item| drilled(item).is_some()),
    reach: |scene| scene.rules.largest(Constraint::HoleToHole),
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let Some(hole) = scene.holes.of(id) else { return };
        for near in scene.holes.near(&hole.bounds, (HOLE_TO_HOLE.reach)(scene)) {
            // The first of the two in the board's lists looks at both.
            if let Some(other) = scene.item(near.id).filter(|_| near.id > id) {
                out.extend(check_pair(scene, [id, near.id], [item, other]));
            }
        }
    },
};

/// The middle and width of a round hole. Slots are milled after drilling, so they do no harm.
fn drilled(item: Item) -> Option<(Point, Nm)> {
    match item {
        Item::Via(v) => Some((v.at, v.drill)),
        Item::Pad(f, p) => {
            let (w, h) = p.drill?;
            (w == h).then_some((f.place.apply(p.at), w))
        }
        _ => None,
    }
}

fn check_pair(scene: &Scene, ids: [ItemId; 2], [a, b]: [Item; 2]) -> Option<Finding> {
    let ((at, width), (other_at, other_width)) = (drilled(a)?, drilled(b)?);
    let is_burned = |item| matches!(item, Item::Via(v) if v.kind == ViaKind::Micro);
    if is_burned(a) && is_burned(b) {
        return None;
    }
    if let (Item::Via(v), Item::Via(w)) = (a, b) {
        // Vias that share no layer are drilled in different boards before those are pressed together.
        let is_apart = v.span.1 < w.span.0 || w.span.1 < v.span.0;
        if is_apart {
            return None;
        }
    }
    let between = at.distance(other_at);
    if between < TOLERANCE as f64 {
        return Some(Finding::new(Kind::HolesOnHoles, ids, at));
    }
    let asked = scene.rules.ask(Constraint::HoleToHole, a, Some(b), None);
    let found = (between - (width / 2 + other_width / 2) as f64).max(0.0).floor();
    // Holes that run into each other break drills even where no distance is asked for.
    let is_close = found < too_near(asked.least()) && asked.min.is_none_or(|min| min >= 0);
    let finding = Finding::new(Kind::HoleToHole, ids, at).because(&asked);
    is_close.then(|| finding.measured(Limit::AtLeast(asked.least()), found))
}
