//! The limits of the board in a project file.
//!
//! The names are those of KiCad's `pcbnew/board_design_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Limit, Limits};
use serde_json::Value;

use super::{length, millimetres};
use crate::json_text::{JsonText, Step::Key};

fn key(limit: Limit) -> &'static str {
    match limit {
        Limit::Clearance => "min_clearance",
        Limit::TrackWidth => "min_track_width",
        Limit::ViaSize => "min_via_diameter",
        Limit::AnnularRing => "min_via_annular_width",
        Limit::Hole => "min_through_hole_diameter",
        Limit::HoleToHole => "min_hole_to_hole",
        Limit::HoleToCopper => "min_hole_clearance",
        Limit::CopperToEdge => "min_copper_edge_clearance",
    }
}

/// Reads the `design_settings` of a project file.
pub(super) fn read(json: &Value) -> Limits {
    let mut limits = Limits::default();
    for limit in Limit::ALL {
        limit.set(&mut limits, length(&json["rules"], key(limit)));
    }
    limits
}

/// Writes those that are different. One that isn't set goes, and KiCad then has a value of its own for it.
pub(super) fn write(text: &mut JsonText, old: &Limits, new: &Limits) {
    for limit in Limit::ALL.into_iter().filter(|limit| limit.of(old) != limit.of(new)) {
        let path = ["board", "design_settings", "rules", key(limit)].map(Key);
        match limit.of(new) {
            Some(length) => text.set(&path, &millimetres(length)),
            None => text.remove(&path),
        }
    }
}
