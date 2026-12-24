//! What the project's own rules say must hold.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_misc.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_rules::Constraint;

use super::{Check, Finding, Kind, item_of, items, never_near, position};

pub(super) const ASSERTIONS: Check = Check {
    kinds: &[Kind::Assertion],
    subjects: |scene| match scene.rules.has_custom(Constraint::Assertion) {
        true => items(scene, |_, _| true),
        false => Vec::new(),
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        for answer in scene.rules.failed_assertions(item) {
            let finding = Finding::new(Kind::Assertion, [id], position(item)).because(&answer);
            out.push(match scene.rules.assertion(answer.reason) {
                Some(test) => finding.noting(test),
                None => finding,
            });
        }
    },
};
