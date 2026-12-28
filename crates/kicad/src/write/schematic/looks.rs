//! How lines and texts are drawn.
//!
//! The words and their order are ported from KiCad's `common/eda_text.cpp`, `common/stroke_params.cpp` and
//! `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_common.cpp`. Copyright The KiCad Developers, see
//! AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::text::justify;
use super::words::Words;
use crate::schematic::are_usual_margins;
use crate::{Error, Node, length, number, quote};

/// Puts `text` where the list has something that starts with the word `name`, or after the last thing in it that
/// starts with one of `after`. Without a text it takes that thing out.
pub(super) fn put(f: &mut Fragment, list: Node, name: &str, after: &[&str], text: Option<&str>) -> Result<(), Error> {
    match (list.args().find(|n| n.word() == name.as_bytes()), text) {
        (Some(old), Some(text)) => f.replace(old, text),
        (Some(old), None) => f.remove(old),
        (None, Some(text)) => f.insert(list, after, text),
        (None, None) => Ok(()),
    }
}

pub(super) fn colour([r, g, b, a]: [u8; 4]) -> String {
    // Read back, the opacity has to give the same step of 255.
    format!("(color {r} {g} {b} {})", number((a as f64 / 255.0 * 1e6).round() / 1e6))
}

/// `usual` is the word for a line whose style nobody chose.
pub(super) fn stroke(width: Nm, style: LineStyle, own: Option<[u8; 4]>, usual: &str) -> String {
    let style = match style {
        LineStyle::Solid => usual,
        LineStyle::Dash => "dash",
        LineStyle::Dot => "dot",
        LineStyle::DashDot => "dash_dot",
        LineStyle::DashDotDot => "dash_dot_dot",
    };
    let own = own.map_or(String::new(), |c| format!(" {}", colour(c)));
    format!("(stroke (width {}) (type {style}){own})", length(width))
}

pub(super) fn fill(fill: SchFill) -> String {
    let kind = match fill {
        SchFill::None | SchFill::Pattern(Fill::None) => "none",
        SchFill::Outline | SchFill::Pattern(Fill::Solid) => "outline",
        SchFill::Background => "background",
        SchFill::Colour(own) => return format!("(fill (type color) {})", colour(own)),
        SchFill::Pattern(Fill::Hatch) => "hatch",
        SchFill::Pattern(Fill::ReverseHatch) => "reverse_hatch",
        SchFill::Pattern(Fill::CrossHatch) => "cross_hatch",
    };
    format!("(fill (type {kind}))")
}

/// What KiCad leaves round a text in a cell when nobody chose it.
pub(super) fn usual_margins(letter_height: Nm) -> String {
    let margin = length(letter_height * 3 / 4);
    format!("(margins {margin} {margin} {margin} {margin})")
}

impl Words {
    /// How a new text is drawn. `hidden` is for a field in a file that says so here.
    pub fn effects(self, style: &TextStyle, hidden: bool) -> String {
        let mut font = String::new();
        if let Some(face) = &style.face {
            let _ = write!(font, " (face {})", quote(face));
        }
        // Files give the height first.
        let _ = write!(font, " (size {} {})", length(style.size.1), length(style.size.0));
        if let Some(thickness) = style.thickness {
            let _ = write!(font, " (thickness {})", length(thickness));
        }
        for (on, name) in [(style.bold, "bold"), (style.italic, "italic")] {
            if on {
                let _ = write!(font, " {}", self.font_flag(name));
            }
        }
        let justify = justify(style).map_or(String::new(), |j| format!(" {j}"));
        let hide = if hidden {
            format!(" {}", self.hide())
        } else {
            String::new()
        };
        format!("(effects (font{font}){justify}{hide})")
    }

    /// Changes how the text in the list `node` is drawn.
    pub fn restyle(self, f: &mut Fragment, node: Node, old: &TextStyle, new: &TextStyle) -> Result<(), Error> {
        if old == new {
            return Ok(());
        }
        let Some(effects) = node.get("effects") else {
            return f.insert(
                node,
                &["at", "size", "stroke", "fill", "hide"],
                &self.effects(new, false),
            );
        };
        let Some(font) = effects.get("font") else {
            return f.replace(effects, &self.effects(new, false));
        };
        if old.face != new.face {
            let face = new.face.as_ref().map(|face| format!("(face {})", quote(face)));
            put(f, font, "face", &[], face.as_deref())?;
        }
        if old.size != new.size {
            // Margins that nobody chose go by the letters.
            let margins = node.get("margins");
            if let Some(margins) = margins.filter(|given| are_usual_margins(*given, old.size.1, 0)) {
                f.replace(margins, &usual_margins(new.size.1))?;
            }
            let size = format!("(size {} {})", length(new.size.1), length(new.size.0));
            put(f, font, "size", &["face"], Some(&size))?;
        }
        if old.thickness != new.thickness {
            let thickness = new.thickness.map(|t| format!("(thickness {})", length(t)));
            put(f, font, "thickness", &["size", "line_spacing"], thickness.as_deref())?;
        }
        let place = &["size", "line_spacing", "thickness", "bold"];
        for (name, was, is) in [("bold", old.bold, new.bold), ("italic", old.italic, new.italic)] {
            if was != is {
                put(f, font, name, place, is.then(|| self.font_flag(name)).as_deref())?;
            }
        }
        if (old.h, old.v) != (new.h, new.v) {
            put(f, effects, "justify", &["font"], justify(new).as_deref())?;
        }
        Ok(())
    }
}
