//! How the copper of a zone is made, and how pads are joined to it, as KiCad 10 writes it.
//!
//! The words and their order are ported from `format( const ZONE* )` in KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::*;

use super::names::Names;
use crate::{length, number, quote};

/// The `fill` list of a zone.
pub(super) fn fill_settings(z: &Zone) -> String {
    let mut out = "(fill".to_owned();
    out.push_str(if z.fills.is_empty() { "" } else { " yes" });
    if let PourStyle::Hatched(_) = z.pour.style {
        out.push_str(" (mode hatch)");
    }
    let (gap, spoke) = (length(z.spoke_gap), length(z.spoke_width));
    let _ = write!(out, " (thermal_gap {gap}) (thermal_bridge_width {spoke})");
    let _ = match z.pour.corners {
        Corners::Sharp => Ok(()),
        Corners::Chamfer(size) => write!(out, " (smoothing chamfer) (radius {})", length(size)),
        Corners::Fillet(radius) => write!(out, " (smoothing fillet) (radius {})", length(radius)),
    };
    let _ = match z.pour.islands {
        Islands::Remove => write!(out, " (island_removal_mode 0)"),
        Islands::Keep => write!(out, " (island_removal_mode 1)"),
        // Of the numbers KiCad writes, this one alone may be a whole number of square nanometres.
        Islands::RemoveBelow(least) => write!(
            out,
            " (island_removal_mode 2) (island_area_min {})",
            number(least / 1e12)
        ),
    };
    if let PourStyle::Hatched(hatch) = &z.pour.style {
        out.push_str(&hatch_settings(hatch));
    }
    out + ")"
}

fn hatch_settings(hatch: &Hatch) -> String {
    let smoothing = match hatch.smoothing {
        Smoothing::None => String::new(),
        kind => {
            let level = match kind {
                Smoothing::Fillet => 2,
                Smoothing::FineFillet => 3,
                _ => 1,
            };
            let share = number(hatch.smoothed);
            format!(" (hatch_smoothing_level {level}) (hatch_smoothing_value {share})")
        }
    };
    format!(
        " (hatch_thickness {}) (hatch_gap {}) (hatch_orientation {}){smoothing} \
         (hatch_border_algorithm hatch_thickness) (hatch_min_hole_area {})",
        length(hatch.width),
        length(hatch.gap),
        number(hatch.angle),
        number(hatch.smallest_hole)
    )
}

/// The lists that move the grid of a hatch on single layers.
pub(super) fn hatch_offsets(names: &Names, z: &Zone) -> String {
    let PourStyle::Hatched(hatch) = &z.pour.style else {
        return String::new();
    };
    let offset = |(&layer, at): (&LayerId, &Point)| {
        let (x, y) = (length(at.x), length(at.y));
        format!(
            " (property (layer {}) (hatch_position (xy {x} {y})))",
            quote(names.layer(layer))
        )
    };
    hatch.offsets.iter().map(offset).collect()
}

/// What a zone does with pads that do not say so themselves, as the word before its clearance.
pub(super) fn join_word(join: PadJoin) -> &'static str {
    match join {
        PadJoin::Spokes => "",
        PadJoin::Solid => " yes",
        PadJoin::None => " no",
        PadJoin::SpokesOnHoles => " thru_hole_only",
    }
}

/// The list by which a pad or footprint says how it is joined.
pub(super) fn zone_connect(join: Option<PadJoin>) -> String {
    let number = match join {
        None => return String::new(),
        Some(PadJoin::None) => 0,
        Some(PadJoin::Spokes) => 1,
        Some(PadJoin::Solid) => 2,
        Some(PadJoin::SpokesOnHoles) => 3,
    };
    format!(" (zone_connect {number})")
}

/// What a pad asks for itself, except whether copper keeps clear of its hull.
pub(super) fn joining(own: &PadJoining) -> String {
    let mut out = zone_connect(own.join);
    if let Some(width) = own.spoke_width {
        let _ = write!(out, " (thermal_bridge_width {})", length(width));
    }
    if let Some(angle) = own.spoke_angle {
        let _ = write!(out, " (thermal_bridge_angle {})", number(angle));
    }
    if let Some(gap) = own.gap {
        let _ = write!(out, " (thermal_gap {})", length(gap));
    }
    out
}
