//! What a pad or via asks of the teardrops where tracks meet it, and what the board setup gives new ones.
//!
//! The fields and their defaults are those of `TEARDROP_PARAMETERS` in KiCad's
//! `pcbnew/teardrop/teardrop_parameters.h`.
//! Copyright (C) 2021 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use crate::{MM, Nm};

/// How the teardrops of one pad or via are shaped, and whether it has them at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teardrop {
    pub enabled: bool,
    /// Its length along the track as a share of the width of the pad or via.
    pub length_ratio: f64,
    /// The longest it may be. 0 for no limit.
    pub max_length: Nm,
    /// Its width where it meets the pad or via, as a share of the pad's or via's width.
    pub width_ratio: f64,
    /// The widest it may be. 0 for no limit.
    pub max_width: Nm,
    /// Sides that curve in towards the track rather than straight ones.
    pub curved: bool,
    /// A track at least this share of the width of the pad or via gets none.
    pub filter_ratio: f64,
    /// A track too short for the whole length may lend some of the next one.
    pub two_segments: bool,
    /// A pad or via within an area of its own net gets one as well.
    pub in_areas: bool,
}

impl Default for Teardrop {
    fn default() -> Self {
        Self {
            enabled: false,
            length_ratio: 0.5,
            max_length: MM,
            width_ratio: 1.0,
            max_width: 2 * MM,
            curved: false,
            filter_ratio: 0.9,
            two_segments: true,
            in_areas: false,
        }
    }
}

/// What the board setup says of teardrops: the shapes new ones get, and what gets them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeardropSetup {
    /// For vias and round pads.
    pub round: Teardrop,
    /// For pads of other shapes.
    pub rect: Teardrop,
    pub vias: bool,
    pub through_pads: bool,
    pub surface_pads: bool,
    /// Only round pads, whatever the other two say.
    pub round_only: bool,
}

impl Default for TeardropSetup {
    /// As in `TEARDROP_PARAMETERS_LIST`.
    fn default() -> Self {
        Self {
            round: Teardrop::default(),
            rect: Teardrop::default(),
            vias: true,
            through_pads: true,
            surface_pads: true,
            round_only: false,
        }
    }
}
