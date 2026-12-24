//! Holes that are too small or too large to drill.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_hole_size.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::ViaKind;
use ecad_rules::{Constraint, Item};

use super::{Check, Kind, Measured, item_of, items, never_near, out_of_range};

pub(super) const HOLE_SIZE: Check = Check {
    kinds: &[Kind::HoleSize, Kind::MicroViaHoleSize],
    subjects: |scene| items(scene, |_, item| hole(item).is_some()),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let Some((short, long)) = hole(item) else { return };
        let (kind, at) = match item {
            Item::Via(v) if v.kind == ViaKind::Micro => (Kind::MicroViaHoleSize, v.at),
            Item::Via(v) => (Kind::HoleSize, v.at),
            Item::Pad(f, p) => (Kind::HoleSize, f.place.apply(p.at)),
            _ => return,
        };
        let asked = scene.rules.ask(Constraint::HoleSize, item, None, None);
        let found = Measured { short, long };
        out.extend(out_of_range(kind, vec![id], at, &asked, found));
    },
};

/// The short and the long side.
fn hole(item: Item) -> Option<(f64, f64)> {
    match item {
        Item::Via(v) => Some((v.drill as f64, v.drill as f64)),
        Item::Pad(_, p) => p.drill.map(|(w, h)| (w.min(h) as f64, w.max(h) as f64)),
        _ => None,
    }
}
