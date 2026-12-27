//! Dimensions that are new or that changed, written as KiCad 10 does. One that only moved is moved in `carried`.
//!
//! The words and their order are ported from KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::*;

use super::Writer;
use super::carried::motion_of;
use super::points::pts;
use super::thing::Thing;
use crate::{Node, length, quote};

/// The first version that says which way arrows point, and that has `(keep_text_aligned yes)` for a word alone.
const WITH_ARROWS: u32 = 20241030;

impl Writer<'_> {
    /// The new text of a dimension that did more than move. It keeps the name it has in the file.
    pub fn redrawn_dimension(&self, node: Node, old: &Thing, new: &Thing) -> Option<String> {
        let (before, after) = (old.dimension?, new.dimension?);
        if old.counts() == new.counts() && is_same_elsewhere(before, after) && motion_of(old, new).is_some() {
            return None;
        }
        let named = node.args().find(|n| matches!(n.head(), b"uuid" | b"tstamp"));
        let name = named.map_or_else(String::new, |n| String::from_utf8_lossy(n.source()).into_owned());
        Some(self.fresh_dimension(after, new.locked, &name))
    }

    /// `name` is the list with its uuid, which its text has as well.
    pub fn fresh_dimension(&self, d: &Dimension, is_locked: bool, name: &str) -> String {
        let (kind, own) = match d.kind {
            DimensionKind::Aligned => ("aligned", format!("(height {})", length(d.height))),
            DimensionKind::Orthogonal { is_upright } => (
                "orthogonal",
                format!("(height {}) (orientation {})", length(d.height), u8::from(is_upright)),
            ),
            DimensionKind::Radial { on } => ("radial", format!("(leader_length {})", length(on))),
            DimensionKind::Leader { .. } => ("leader", String::new()),
            DimensionKind::Centre => ("center", String::new()),
        };
        let lock = if is_locked {
            self.names.flag_text("locked")
        } else {
            String::new()
        };
        let mut out = format!(
            "(dimension (type {kind}) {lock} (layer {}) {name} {} {own}",
            quote(self.names.layer(d.layer)),
            pts(&[d.start, d.end])
        );
        if d.kind != DimensionKind::Centre {
            let _ = write!(out, " {}", self.dimension_format(&d.value));
        }
        let _ = write!(out, " {}", self.dimension_style(d));
        if let Some(text) = &d.text {
            let start = format!("gr_text {}", quote(&text.text));
            let _ = write!(
                out,
                " {}",
                self.fresh_text(text, &start, "", &mut || name.to_owned(), None)
            );
        }
        out + ")"
    }

    fn dimension_format(&self, value: &DimensionValue) -> String {
        let unit = match value.unit {
            Some(DimensionUnit::Inches) => 0,
            Some(DimensionUnit::Mils) => 1,
            Some(DimensionUnit::Millimetres) => 2,
            None => 3,
        };
        let shown = match value.unit_shown {
            UnitShown::No => 0,
            UnitShown::Plain => 1,
            UnitShown::InBrackets => 2,
        };
        let said = value
            .said
            .as_deref()
            .map(|said| format!(" (override_value {})", quote(said)));
        format!(
            "(format (prefix {}) (suffix {}) (units {unit}) (units_format {shown}) (precision {}){}{})",
            quote(&value.prefix),
            quote(&value.suffix),
            value.precision,
            said.unwrap_or_default(),
            self.dimension_flag("suppress_zeroes", value.is_short)
        )
    }

    fn dimension_style(&self, d: &Dimension) -> String {
        let style = &d.style;
        let place = match d.text_place {
            TextPlace::Outside => 0,
            TextPlace::Inline => 1,
            TextPlace::Free => 2,
        };
        let mut out = format!(
            "(style (thickness {}) (arrow_length {}) (text_position_mode {place})",
            length(style.line_width),
            length(style.arrow)
        );
        if matches!(d.kind, DimensionKind::Aligned | DimensionKind::Orthogonal { .. }) {
            if style.is_inward || self.names.version >= WITH_ARROWS {
                let way = if style.is_inward { "inward" } else { "outward" };
                let _ = write!(out, " (arrow_direction {way})");
            }
            let _ = write!(out, " (extension_height {})", length(style.past));
        }
        if let DimensionKind::Leader { frame } = d.kind {
            let frame = match frame {
                TextBorder::None => 0,
                TextBorder::Box => 1,
                TextBorder::Circle => 2,
            };
            let _ = write!(out, " (text_frame {frame})");
        }
        let _ = write!(out, " (extension_offset {})", length(style.gap));
        out + &self.dimension_flag("keep_text_aligned", d.is_aligned) + ")"
    }

    fn dimension_flag(&self, name: &str, is_on: bool) -> String {
        match is_on {
            false => String::new(),
            true if self.names.version < WITH_ARROWS => format!(" {name}"),
            true => format!(" ({name} yes)"),
        }
    }
}

/// Whether two dimensions differ only in where they are. What the text itself is like is changed in the file.
fn is_same_elsewhere(a: &Dimension, b: &Dimension) -> bool {
    let is_same_kind = match (a.kind, b.kind) {
        (DimensionKind::Orthogonal { .. }, DimensionKind::Orthogonal { .. }) => true,
        (a, b) => a == b,
    };
    is_same_kind && (a.style, &a.value, a.text_place, a.is_aligned) == (b.style, &b.value, b.text_place, b.is_aligned)
}
