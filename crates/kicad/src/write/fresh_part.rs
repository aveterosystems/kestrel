//! New parts, written as KiCad 10 does.
//!
//! The words and their order are ported from KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::fmt::Write;
use std::sync::Arc;

use ecad_model::*;

use super::Writer;
use super::fresh::On;
use super::part::flag_words;
use super::points::at;
use super::pour::{joining, zone_connect};
use super::teardrops::fresh_teardrop;
use crate::board::PAD_USES;
use crate::{Error, length, number, quote};

impl Writer<'_> {
    pub fn fresh_part(&self, f: &Footprint, name: &mut dyn FnMut() -> String) -> Result<String, Error> {
        let lock = if f.locked {
            self.names.flag_text("locked")
        } else {
            String::new()
        };
        let layer = if f.side == Side::Bottom { "B.Cu" } else { "F.Cu" };
        let layer = self.new.layer(layer).map_or(layer, |l| self.names.layer(l));
        let uuid = if f.uuid.is_empty() {
            name()
        } else {
            self.names.uuid(&f.uuid)
        };
        let mut out = format!(
            "(footprint {} {lock} (layer {}) {uuid} {}",
            quote(&f.library),
            quote(layer),
            place(f)
        );
        if let Some(words) = &f.description {
            let _ = write!(out, " (descr {})", quote(words));
        }
        self.fresh_properties(f, &mut out, name);
        for (word, value) in [
            ("path", f.path.as_deref()),
            ("sheetname", f.property("Sheetname")),
            ("sheetfile", f.property("Sheetfile")),
        ] {
            if let Some(value) = value {
                let _ = write!(out, " ({word} {})", quote(value));
            }
        }
        if let Some(clearance) = f.clearance {
            let _ = write!(out, " (clearance {})", length(clearance));
        }
        out.push_str(&zone_connect(f.pad_join));
        out.push_str(&attributes(&f.flags));
        if !f.net_ties.is_empty() {
            let groups: Vec<_> = f.net_ties.iter().map(|g| quote(&g.join(","))).collect();
            let _ = write!(out, " (net_tie_pad_groups {})", groups.join(" "));
        }
        let join = if f.same_numbers_join { "yes" } else { "no" };
        let _ = write!(out, " (duplicate_pad_numbers_are_jumpers {join})");
        if !f.joined_pads.is_empty() {
            let numbers = |group: &[Arc<str>]| group.iter().map(|n| quote(n)).collect::<Vec<_>>().join(" ");
            let groups = f.joined_pads.iter().map(|group| format!(" ({})", numbers(group)));
            let _ = write!(out, " (jumper_pad_groups{})", groups.collect::<String>());
        }
        if f.private.layers != LayerSet::default() {
            let names: String = f
                .private
                .layers
                .iter()
                .map(|l| format!(" {}", quote(self.names.layer(l))))
                .collect();
            let _ = write!(out, " (private_layers{names})");
        }
        for s in f.shapes.iter().chain(&f.private.shapes) {
            let _ = write!(out, " {}", self.fresh_shape(s, On::Part, "", name)?);
        }
        for t in f.texts.iter().chain(&f.private.texts) {
            let start = format!("fp_text user {}", quote(&t.text));
            let _ = write!(out, " {}", self.fresh_text(t, &start, "", name, Some(&f.place)));
        }
        for p in &f.pads {
            let _ = write!(out, " {}", self.fresh_pad(p, name)?);
        }
        f.zones
            .iter()
            .for_each(|z| out += &format!(" {}", self.fresh_zone(z, name)));
        out.push_str(" (embedded_fonts no)");
        f.models.iter().for_each(|m| out += &format!(" {}", model(m)));
        Ok(out + ")")
    }

    fn fresh_properties(&self, f: &Footprint, out: &mut String, name: &mut dyn FnMut() -> String) {
        // These two have words of their own.
        let listed = f
            .properties
            .iter()
            .filter(|p| !matches!(&*p.name, "Sheetname" | "Sheetfile"));
        for p in listed {
            let start = format!("property {} {}", quote(&p.name), quote(&p.value));
            let text = match &p.text {
                Some(t) => self.fresh_text(t, &start, "", name, Some(&f.place)),
                None => format!("({start})"),
            };
            let _ = write!(out, " {text}");
        }
    }

    pub fn fresh_pad(&self, p: &Pad, name: &mut dyn FnMut() -> String) -> Result<String, Error> {
        let kind = kind_name(p.kind);
        let turned = if p.angle == 0.0 {
            String::new()
        } else {
            format!(" {}", number(p.angle))
        };
        let mut out = format!(
            "(pad {} {kind} {} (at {} {}{turned}) (size {} {})",
            quote(&p.number),
            shape_name(&p.shape),
            length(p.at.x),
            length(p.at.y),
            length(p.size.0),
            length(p.size.1)
        );
        if let PadShape::Trapezoid { delta } = p.shape {
            let _ = write!(out, " {}", at("rect_delta", delta));
        }
        out.push_str(&hole(p));
        if let Some((word, _)) = PAD_USES.iter().find(|(_, used_as)| *used_as == p.used_as) {
            let _ = write!(out, " (property {word})");
        }
        out.push_str(&self.fresh_machining(p.machining.as_deref()));
        let _ = write!(out, " {}", self.names.layers(p.layers, true));
        if p.kind == PadKind::Through {
            out.push_str(" (remove_unused_layers no)");
        }
        out.push_str(&corners(&p.shape));
        if p.net != NetId::NONE {
            let _ = write!(out, " {}", self.names.net(p.net, true));
        }
        if let Some(function) = &p.function {
            let _ = write!(out, " (pinfunction {})", quote(function));
        }
        if !p.pin_type.is_empty() {
            let _ = write!(out, " (pintype {})", quote(&p.pin_type));
        }
        let lengths = [
            ("solder_mask_margin", p.mask_margin),
            ("solder_paste_margin", p.paste_margin),
            ("clearance", p.clearance),
        ];
        for (word, value) in lengths {
            if let Some(value) = value {
                let _ = write!(out, " ({word} {})", length(value));
            }
        }
        if let Some(ratio) = p.paste_ratio {
            let _ = write!(out, " (solder_paste_margin_ratio {})", number(ratio));
        }
        out.push_str(&joining(&p.joining));
        let clearance = if p.joining.hull { "convexhull" } else { "outline" };
        out.push_str(&self.primitives(&p.shape, &format!(" (clearance {clearance})"), name)?);
        out.push_str(&fresh_teardrop(&p.teardrop));
        let _ = write!(out, " {} ", name());
        out.push_str(&self.pad_padstack(p, |look| self.fresh_look(look, name))?);
        Ok(out + ")")
    }

    /// The drawings of a shape of its own. `start` is what stands before its other options.
    fn primitives(&self, shape: &PadShape, start: &str, name: &mut dyn FnMut() -> String) -> Result<String, Error> {
        let PadShape::Custom { rect, parts } = shape else {
            return Ok(String::new());
        };
        let anchor = if *rect { "rect" } else { "circle" };
        let mut out = format!(" (options{start} (anchor {anchor})) (primitives");
        for s in parts {
            let _ = write!(out, " {}", self.fresh_shape(s, On::Pad, "", name)?);
        }
        Ok(out + ")")
    }

    /// What a padstack says about a pad on one layer.
    fn fresh_look(&self, look: &PadLook, name: &mut dyn FnMut() -> String) -> Result<String, Error> {
        let (width, height) = (length(look.size.0), length(look.size.1));
        let mut out = format!("(shape {}) (size {width} {height})", shape_name(&look.shape));
        if let PadShape::Trapezoid { delta } = look.shape {
            let _ = write!(out, " {}", at("rect_delta", delta));
        }
        if look.offset != Point::ZERO {
            let _ = write!(out, " {}", at("offset", look.offset));
        }
        Ok(out + &corners(&look.shape) + &self.primitives(&look.shape, "", name)?)
    }
}

fn place(f: &Footprint) -> String {
    let (x, y) = (length(f.place.at.x), length(f.place.at.y));
    if f.place.angle == 0.0 {
        format!("(at {x} {y})")
    } else {
        format!("(at {x} {y} {})", number(f.place.angle))
    }
}

fn attributes(flags: &FootprintFlags) -> String {
    let words = flag_words(flags).into_iter().filter(|(on, _)| *on);
    let words: String = words.map(|(_, word)| format!(" {word}")).collect();
    if words.is_empty() {
        words
    } else {
        format!(" (attr{words})")
    }
}

pub(super) fn kind_name(kind: PadKind) -> &'static str {
    match kind {
        PadKind::Smd => "smd",
        PadKind::Through => "thru_hole",
        PadKind::Unplated => "np_thru_hole",
        PadKind::Edge => "connect",
    }
}

pub(super) fn shape_name(shape: &PadShape) -> &'static str {
    match shape {
        PadShape::Circle => "circle",
        PadShape::Rect => "rect",
        PadShape::Oval => "oval",
        PadShape::Trapezoid { .. } => "trapezoid",
        PadShape::RoundRect { .. } | PadShape::Chamfered { .. } => "roundrect",
        PadShape::Custom { .. } => "custom",
    }
}

pub(super) fn hole(p: &Pad) -> String {
    let size = match p.drill {
        Some((w, h)) if w != h => format!(" oval {} {}", length(w), length(h)),
        Some((w, _)) => format!(" {}", length(w)),
        None if p.offset == Point::ZERO => return String::new(),
        None => String::new(),
    };
    let offset = if p.offset == Point::ZERO {
        String::new()
    } else {
        format!(" {}", at("offset", p.offset))
    };
    format!(" (drill{size}{offset})")
}

pub(super) fn corners(shape: &PadShape) -> String {
    match shape {
        PadShape::RoundRect { ratio } => format!(" (roundrect_rratio {})", number(*ratio)),
        PadShape::Chamfered { ratio, round, corners } => {
            let names = [" top_left", " top_right", " bottom_right", " bottom_left"];
            let cut: String = names
                .into_iter()
                .zip(corners)
                .filter(|(_, on)| **on)
                .map(|(name, _)| name)
                .collect();
            let (round, ratio) = (number(*round), number(*ratio));
            format!(" (roundrect_rratio {round}) (chamfer_ratio {ratio}) (chamfer{cut})")
        }
        _ => String::new(),
    }
}

/// A 3D model with where it stands.
pub(super) fn model(m: &Model3d) -> String {
    let xyz = |word: &str, v: [f64; 3]| format!(" ({word} (xyz {}))", v.map(number).join(" "));
    let path: &Arc<str> = &m.path;
    let hide = if m.visible { "" } else { " (hide yes)" };
    let opacity = if m.opacity == 1.0 {
        String::new()
    } else {
        format!(" (opacity {})", number(m.opacity))
    };
    let (offset, scale, rotate) = (xyz("offset", m.offset), xyz("scale", m.scale), xyz("rotate", m.rotate));
    format!("(model {}{hide}{opacity}{offset}{scale}{rotate})", quote(path))
}
