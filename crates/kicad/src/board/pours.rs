//! How the copper of a zone is made, and how pads and footprints ask to be joined to it.
//!
//! The words and what they mean when they are missing are those of KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::BTreeMap;

use ecad_model::*;

use crate::Node;
use crate::values::{first_length, first_number, first_raw, point};

/// `node` is the `fill` of a zone.
pub(super) fn read_pour(node: Node, offsets: BTreeMap<LayerId, Point>) -> Pour {
    let whole = |name: &str| node.get(name).and_then(first_number).map_or(0, |n| n as i64);
    let radius = node.get("radius").and_then(first_length).unwrap_or(0);
    Pour {
        style: match node.get("mode").map(first_raw) {
            Some(b"hatch") => PourStyle::Hatched(read_hatch(node, offsets)),
            _ => PourStyle::Solid,
        },
        corners: match node.get("smoothing").map(first_raw) {
            Some(b"chamfer") => Corners::Chamfer(radius),
            Some(b"fillet") => Corners::Fillet(radius),
            _ => Corners::Sharp,
        },
        islands: match whole("island_removal_mode") {
            1 => Islands::Keep,
            // The file has square millimetres.
            2 => Islands::RemoveBelow(node.get("island_area_min").and_then(first_number).unwrap_or(0.0) * 1e12),
            _ => Islands::Remove,
        },
    }
}

fn read_hatch(node: Node, offsets: BTreeMap<LayerId, Point>) -> Hatch {
    let usual = Hatch::default();
    let length = |name: &str| node.get(name).and_then(first_length);
    let number = |name: &str| node.get(name).and_then(first_number);
    Hatch {
        width: length("hatch_thickness").unwrap_or(usual.width),
        gap: length("hatch_gap").unwrap_or(usual.gap),
        angle: number("hatch_orientation").unwrap_or(usual.angle),
        smoothing: match number("hatch_smoothing_level").unwrap_or(0.0) as i64 {
            0 => Smoothing::None,
            1 => Smoothing::Chamfer,
            2 => Smoothing::Fillet,
            _ => Smoothing::FineFillet,
        },
        smoothed: number("hatch_smoothing_value").unwrap_or(usual.smoothed),
        smallest_hole: number("hatch_min_hole_area").unwrap_or(usual.smallest_hole),
        offsets,
    }
}

/// How far the grid of a hatch is moved on single layers, for a zone or for the whole board.
/// `layer_of` finds the layer that a list names.
pub(crate) fn hatch_offsets(node: Node, layer_of: impl Fn(Node) -> Option<LayerId>) -> BTreeMap<LayerId, Point> {
    let of = |property: Node| {
        let offset = property.get("hatch_position")?.get("xy").and_then(point)?;
        Some((layer_of(property.get("layer")?)?, offset))
    };
    node.all("property").filter_map(of).collect()
}

/// `(zone_connect 2)`, in a pad or a footprint.
pub(super) fn read_join(node: Node) -> Option<PadJoin> {
    match node.arg(0)?.integer()? {
        0 => Some(PadJoin::None),
        1 => Some(PadJoin::Spokes),
        2 => Some(PadJoin::Solid),
        3 => Some(PadJoin::SpokesOnHoles),
        _ => None,
    }
}
