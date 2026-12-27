//! The limits for the whole board.

use ecad_model::{Limits, MoreLimits, Nm};

/// What the project says, or else what KiCad's `include/board_design_settings.h` does.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoardLimits {
    pub clearance: Nm,
    pub track_width: Nm,
    pub connection_width: Nm,
    pub via_size: Nm,
    pub annular_ring: Nm,
    pub hole: Nm,
    pub micro_via_size: Nm,
    pub micro_via_drill: Nm,
    pub hole_to_hole: Nm,
    pub hole_clearance: Nm,
    pub edge_clearance: Nm,
    pub silk_clearance: Nm,
    pub text_height: Nm,
    pub text_thickness: Nm,
    pub spokes: i64,
}

impl BoardLimits {
    pub fn new(limits: &Limits, more: &MoreLimits) -> Self {
        Self {
            clearance: limits.clearance.unwrap_or(0),
            track_width: limits.track_width.unwrap_or(200_000),
            connection_width: more.connection_width.unwrap_or(0),
            via_size: limits.via_size.unwrap_or(500_000),
            annular_ring: limits.annular_ring.unwrap_or(100_000),
            hole: limits.hole.unwrap_or(300_000),
            micro_via_size: more.micro_via_size.unwrap_or(200_000),
            micro_via_drill: more.micro_via_drill.unwrap_or(100_000),
            hole_to_hole: limits.hole_to_hole.unwrap_or(250_000),
            hole_clearance: limits.hole_clearance.unwrap_or(250_000),
            edge_clearance: limits.edge_clearance.unwrap_or(500_000),
            silk_clearance: more.silk_clearance.unwrap_or(0),
            text_height: more.text_height.unwrap_or(800_000),
            text_thickness: more.text_thickness.unwrap_or(80_000),
            spokes: more.spokes.unwrap_or(2),
        }
    }
}

/// The limits of a board, with KiCad's own where the project says nothing.
pub fn limits_in_force(given: &Limits) -> Limits {
    let all = BoardLimits::new(given, &MoreLimits::default());
    Limits {
        clearance: Some(all.clearance),
        track_width: Some(all.track_width),
        via_size: Some(all.via_size),
        annular_ring: Some(all.annular_ring),
        hole: Some(all.hole),
        hole_to_hole: Some(all.hole_to_hole),
        hole_clearance: Some(all.hole_clearance),
        edge_clearance: Some(all.edge_clearance),
        ..given.clone()
    }
}
