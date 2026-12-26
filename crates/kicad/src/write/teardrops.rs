//! What a pad or via says of its teardrops, as `formatTeardropParameters` in KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp` writes it.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Teardrop;

use super::fragment::Fragment;
use crate::format::{length, number};
use crate::{Error, Node};

/// The words of a via that KiCad writes before its teardrops.
pub(super) const BEFORE_IN_VIA: &[&str] = &[
    "at",
    "size",
    "drill",
    "layers",
    "remove_unused_layers",
    "keep_end_layers",
    "start_end_only",
    "zone_layer_connections",
    "locked",
    "free",
    "padstack",
];

/// The words of a pad that KiCad writes before its teardrops.
pub(super) const BEFORE_IN_PAD: &[&str] = &[
    "size",
    "drill",
    "layers",
    "roundrect_rratio",
    "chamfer_ratio",
    "chamfer",
    "net",
    "pinfunction",
    "pintype",
    "die_length",
    "solder_mask_margin",
    "solder_paste_margin",
    "solder_paste_margin_ratio",
    "clearance",
    "zone_connect",
    "thermal_width",
    "thermal_bridge_width",
    "thermal_gap",
    "thermal_bridge_angle",
    "options",
    "primitives",
];

/// Puts the new settings in place of the old. KiCad leaves the list out when they are its defaults.
pub(super) fn write_teardrop(f: &mut Fragment, node: Node, before: &[&str], new: &Teardrop) -> Result<(), Error> {
    node.all("teardrops").try_for_each(|old| f.remove(old))?;
    if *new == Teardrop::default() {
        return Ok(());
    }
    f.insert(node, before, &teardrop_text(new))
}

/// The list for a new pad or via, or nothing when it has KiCad's defaults.
pub(super) fn fresh_teardrop(teardrop: &Teardrop) -> String {
    if *teardrop == Teardrop::default() {
        String::new()
    } else {
        format!(" {}", teardrop_text(teardrop))
    }
}

fn teardrop_text(t: &Teardrop) -> String {
    let yes = |on: bool| if on { "yes" } else { "no" };
    format!(
        "(teardrops (best_length_ratio {}) (max_length {}) (best_width_ratio {}) (max_width {}) (curved_edges {}) \
         (filter_ratio {}) (enabled {}) (allow_two_segments {}) (prefer_zone_connections {}))",
        number(t.length_ratio),
        length(t.max_length),
        number(t.width_ratio),
        length(t.max_width),
        yes(t.curved),
        number(t.filter_ratio),
        yes(t.enabled),
        yes(t.two_segments),
        yes(!t.in_areas),
    )
}
