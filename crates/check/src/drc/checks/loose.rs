//! Tracks with an end that meets nothing, and vias that are joined on one layer at most.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_connectivity.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_rules::{Constraint, Item};

use super::{Check, Finding, Kind, item_of, items, never_near};

pub(super) const LOOSE: Check = Check {
    kinds: &[Kind::DanglingTrack, Kind::DanglingVia],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Track(_) | Item::Via(_))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        let Some(at) = scene.loose_end(id) else { return };
        out.extend(match item {
            Item::Track(track) => Some(Finding::new(Kind::DanglingTrack, [id], at).on(track.layer)),
            // A rule can only say how bad it is.
            Item::Via(via) => {
                let layer = via.span.0;
                let asked = scene.rules.ask(Constraint::ViaDangling, item, None, Some(layer));
                Some(Finding::new(Kind::DanglingVia, [id], at).on(layer).because(&asked))
            }
            _ => None,
        });
    },
};
