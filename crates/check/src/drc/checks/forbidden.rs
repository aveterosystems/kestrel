//! Things where a rule area or a custom rule does not allow them, and texts on the board's edge.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_disallow.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::LayerKind;
use ecad_rules::Item;

use super::{Check, Finding, Kind, item_of, items, never_near, position};

pub(super) const FORBIDDEN: Check = Check {
    kinds: &[Kind::NotAllowed],
    subjects: |scene| {
        items(
            scene,
            |_, item| !matches!(item, Item::Zone(z, _) if z.keepout.is_some()),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let hole = match item {
            Item::Via(v) => Some(Item::ViaHole(v)),
            Item::Pad(f, p) if p.drill.is_some() => Some(Item::PadHole(f, p)),
            _ => None,
        };
        let answer = [Some(item), hole]
            .into_iter()
            .flatten()
            .find_map(|item| scene.rules.forbidden(item));
        out.extend(answer.map(|answer| Finding::new(Kind::NotAllowed, [id], position(item)).because(&answer)));
    },
};

pub(super) const TEXT_ON_EDGE: Check = Check {
    kinds: &[Kind::TextOnEdge],
    subjects: |scene| {
        items(
            scene,
            |scene, item| matches!(item, Item::Text(t, _) if scene.kind(t.layer) == Some(LayerKind::Edge)),
        )
    },
    reach: never_near,
    run: |scene, subject, out| {
        let found = item_of(scene, subject);
        out.extend(found.map(|(id, item)| Finding::new(Kind::TextOnEdge, [id], position(item))));
    },
};
