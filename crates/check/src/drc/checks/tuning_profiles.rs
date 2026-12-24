//! Net classes that name a tuning profile the project does not have.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_misc.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Point;

use super::{Check, Finding, Kind, Subject, never_near};

pub(super) const TUNING_PROFILES: Check = Check {
    kinds: &[Kind::MissingTuningProfile],
    subjects: |_| vec![Subject::Board],
    reach: never_near,
    run: |scene, _, out| {
        let profiles = scene.rules.settings().tuning_profiles.iter();
        out.extend(profiles.filter(|profile| !profile.is_known).map(|profile| {
            let note = format!("{} names {}", profile.class, profile.name);
            Finding::new(Kind::MissingTuningProfile, [], Point::ZERO).noting(note)
        }));
    },
};
