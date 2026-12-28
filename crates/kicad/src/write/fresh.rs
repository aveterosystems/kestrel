//! New tracks, vias, zones, drawings and texts, written as KiCad 10 does.
//!
//! The words and their order are ported from KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp` and
//! `common/eda_text.cpp`. Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::*;

use super::place::rank;
use super::points::{at, pts};
use super::pour::{fill_settings, hatch_offsets, join_word};
use super::teardrops::fresh_teardrop;
use super::text::{justify, outlines};
use super::thing::Thing;
use super::uuid::uuid_text;
use super::{UNSAVED, Writer};
use crate::{Error, length, number, quote};

/// How a drawn thing is told apart in a part and on the board.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum On {
    Board,
    Part,
    /// In a pad, where a drawing has neither a layer nor a name.
    Pad,
}

impl Writer<'_> {
    /// The text of something that is not in the file yet, with the rank it goes by. `src` makes its names.
    pub fn fresh(&self, thing: &Thing, src: u32) -> Result<Vec<(u8, String)>, Error> {
        let mut count = 0;
        let marking = self.new.markings.get(&src);
        let mut name = || {
            count += 1;
            if let Some(uuid) = marking {
                return self.names.uuid(&uuid_text(*uuid));
            }
            self.names.uuid(&self.uuids.make(src, count - 1))
        };
        if let Some(dimension) = thing.dimension {
            let text = self.fresh_dimension(dimension, thing.locked, &name());
            return Ok(vec![(rank(b"dimension"), text)]);
        }
        let mut added = Vec::new();
        for f in &thing.parts {
            added.push((rank(b"footprint"), self.fresh_part(f, &mut name)?));
        }
        let lock = if thing.locked {
            self.names.flag_text("locked")
        } else {
            String::new()
        };
        for s in &thing.shapes {
            added.push((rank(b"gr_line"), self.fresh_shape(s, On::Board, &lock, &mut name)?));
        }
        for t in &thing.texts {
            let start = format!("gr_text {}", quote(&t.text));
            added.push((rank(b"gr_text"), self.fresh_text(t, &start, &lock, &mut name, None)));
        }
        added.extend(
            thing
                .tracks
                .iter()
                .map(|t| (rank(b"segment"), self.fresh_track(t, &mut name))),
        );
        added.extend(thing.vias.iter().map(|v| (rank(b"via"), self.fresh_via(v, &mut name))));
        added.extend(
            thing
                .zones
                .iter()
                .map(|z| (rank(b"zone"), self.fresh_zone(z, &mut name))),
        );
        Ok(added)
    }

    fn lock(&self, locked: bool) -> String {
        if locked {
            self.names.flag_text("locked")
        } else {
            String::new()
        }
    }

    fn fresh_track(&self, t: &Track, name: &mut dyn FnMut() -> String) -> String {
        let ends = match t.shape {
            TrackShape::Line { start, end } => format!("segment {} {}", at("start", start), at("end", end)),
            TrackShape::Arc(a) => format!("arc {} {} {}", at("start", a.start), at("mid", a.mid), at("end", a.end)),
        };
        let layer = quote(self.names.layer(t.layer));
        let (width, lock) = (length(t.width), self.lock(t.locked));
        format!(
            "({ends} (width {width}) {lock} (layer {layer}) {} {})",
            self.names.net(t.net, false),
            name()
        )
    }

    fn fresh_via(&self, v: &Via, name: &mut dyn FnMut() -> String) -> String {
        let kind = match v.kind {
            ViaKind::Through => "",
            ViaKind::Blind => " blind",
            ViaKind::Buried => " buried",
            ViaKind::Micro => " micro",
        };
        let layers = [v.span.0, v.span.1].map(|l| quote(self.names.layer(l))).join(" ");
        format!(
            "(via{kind} {} (size {}) (drill {}){} (layers {layers}) {} {}{} {}{} {} {})",
            at("at", v.at),
            length(v.size),
            length(v.drill),
            self.fresh_machining(v.machining.as_deref()),
            self.lock(v.locked),
            if v.free { self.names.free() } else { "" },
            cover(&v.cover),
            self.via_padstack(v),
            fresh_teardrop(&v.teardrop),
            self.names.net(v.net, false),
            name()
        )
    }

    pub fn fresh_zone(&self, z: &Zone, name: &mut dyn FnMut() -> String) -> String {
        let mut out = "(zone".to_owned();
        let _ = write!(out, " {}", self.zone_net(z.net));
        let _ = write!(
            out,
            " {} {} {}",
            self.lock(z.locked),
            self.names.layers(z.layers, false),
            if z.uuid == 0 {
                name()
            } else {
                self.names.uuid(&uuid_text(z.uuid))
            }
        );
        if let Some(name) = &z.name {
            let _ = write!(out, " (name {})", quote(name));
        }
        out.push_str(" (hatch edge 0.5)");
        if z.priority > 0 {
            let _ = write!(out, " (priority {})", z.priority);
        }
        if z.teardrop {
            out.push_str(" (attr (teardrop (type padvia)))");
        }
        let join = join_word(z.join);
        let (clearance, width) = (length(z.clearance), length(z.min_width));
        let _ = write!(
            out,
            " (connect_pads{join} (clearance {clearance})) (min_thickness {width})"
        );
        // Older files are taken to have a line round their copper unless they say that they do not.
        if self.names.version < 20250210 {
            out.push_str(" (filled_areas_thickness no)");
        }
        out.push_str(&z.keepout.map_or(String::new(), keepout));
        let _ = write!(out, " {}{}", fill_settings(z), hatch_offsets(self.names, z));
        z.outline
            .iter()
            .for_each(|ring| out += &format!(" (polygon {})", pts(ring)));
        z.fills
            .iter()
            .for_each(|fill| out += &format!(" {}", self.fill_text(fill)));
        out + ")"
    }

    /// `on` is where it is drawn and `lock` what says that it is locked.
    pub fn fresh_shape(
        &self,
        s: &Shape,
        on: On,
        lock: &str,
        name: &mut dyn FnMut() -> String,
    ) -> Result<String, Error> {
        let prefix = if on == On::Part { "fp" } else { "gr" };
        let mut out = format!("({prefix}_{}", outline_text(&s.kind)?);
        let width = length(s.width);
        let _ = match on {
            On::Pad => write!(out, " (width {width})"),
            _ => write!(out, " (stroke (width {width}) (type {}))", style_name(s.style)),
        };
        if matches!(
            s.kind,
            ShapeKind::Polygon(_) | ShapeKind::Rect { .. } | ShapeKind::Circle { .. }
        ) {
            let _ = write!(out, " (fill {})", fill_name(s.fill));
        }
        if on != On::Pad {
            let _ = write!(out, " {lock} (layer {})", quote(self.names.layer(s.layer)));
            if s.net != NetId::NONE {
                let _ = write!(out, " {}", self.names.net(s.net, false));
            }
            let _ = write!(out, " {}", name());
        }
        Ok(out + ")")
    }

    /// `start` is everything before its place. `part` is for a text in a part.
    pub fn fresh_text(
        &self,
        t: &Text,
        start: &str,
        lock: &str,
        name: &mut dyn FnMut() -> String,
        part: Option<&Placement>,
    ) -> String {
        let free = t.src.is_some_and(|n| self.new.free_texts.contains(&n));
        let angle = if part.is_some() && !free {
            t.angle.rem_euclid(180.0)
        } else {
            t.angle
        };
        let place = format!("(at {} {} {})", length(t.at.x), length(t.at.y), number(angle));
        let mut out = format!("({start} {lock} {place}");
        if part.is_some() && free {
            out.push_str(" (unlocked yes)");
        }
        let cut = if t.knockout { " knockout" } else { "" };
        let _ = write!(out, " (layer {}{cut})", quote(self.names.layer(t.layer)));
        if !t.visible {
            out.push_str(" (hide yes)");
        }
        let _ = write!(out, " {} {}", name(), effects(&t.style));
        if let Some(glyphs) = &t.outlines {
            let _ = write!(out, " {}", outlines(&quote(&t.text), t.angle, glyphs, part));
        }
        out + ")"
    }

    /// Unlike a track, a zone without a net does not speak of it, and in older files it gives the name as well.
    fn zone_net(&self, net: NetId) -> String {
        match self.names.net(net, false) {
            _ if net == NetId::NONE => String::new(),
            list if self.names.has_numbers() => {
                format!("{list} (net_name {})", quote(&self.new.nets[net.0 as usize].name))
            }
            list => list,
        }
    }
}

fn outline_text(kind: &ShapeKind) -> Result<String, Error> {
    Ok(match kind {
        ShapeKind::Line { start, end } => format!("line {} {}", at("start", *start), at("end", *end)),
        ShapeKind::Arc(a) => format!("arc {} {} {}", at("start", a.start), at("mid", a.mid), at("end", a.end)),
        ShapeKind::Circle { centre, radius } => {
            let edge = *centre + Point::new(*radius, 0);
            format!("circle {} {}", at("center", *centre), at("end", edge))
        }
        ShapeKind::Rect { a, b, radius } => {
            let round = if *radius > 0 {
                format!(" (radius {})", length(*radius))
            } else {
                String::new()
            };
            format!("rect {} {}{round}", at("start", *a), at("end", *b))
        }
        ShapeKind::Polygon(rings) if rings.len() == 1 => format!("poly {}", pts(&rings[0])),
        ShapeKind::Polygon(_) => return Err(UNSAVED),
        ShapeKind::Bezier(points) => format!("curve {}", pts(points)),
    })
}

fn style_name(style: LineStyle) -> &'static str {
    match style {
        LineStyle::Solid => "solid",
        LineStyle::Dash => "dash",
        LineStyle::Dot => "dot",
        LineStyle::DashDot => "dash_dot",
        LineStyle::DashDotDot => "dash_dot_dot",
    }
}

pub(super) fn fill_name(fill: Fill) -> &'static str {
    match fill {
        Fill::None => "no",
        Fill::Solid => "yes",
        Fill::Hatch => "hatch",
        Fill::ReverseHatch => "reverse_hatch",
        Fill::CrossHatch => "cross_hatch",
    }
}

/// What closes the hole of a via, in the order KiCad has it.
fn cover(cover: &Cover) -> String {
    cover_words(cover).iter().map(|word| format!(" {word}")).collect()
}

/// The same, a list for each word that says something.
pub(super) fn cover_words(cover: &Cover) -> Vec<String> {
    let word = |name: &str, on: Option<bool>| match on {
        Some(on) => format!("({name} {})", if on { "yes" } else { "no" }),
        None => String::new(),
    };
    let sides = |name: &str, [front, back]: [Option<bool>; 2]| {
        let said: Vec<String> = [word("front", front), word("back", back)]
            .into_iter()
            .filter(|word| !word.is_empty())
            .collect();
        if said.is_empty() {
            String::new()
        } else {
            format!("({name} {})", said.join(" "))
        }
    };
    [
        sides("tenting", cover.tented),
        word("capping", cover.capped),
        sides("covering", cover.covered),
        sides("plugging", cover.plugged),
        word("filling", cover.filled),
    ]
    .into_iter()
    .filter(|word| !word.is_empty())
    .collect()
}

/// What a rule area forbids, with a space before it.
pub(super) fn keepout(k: Keepout) -> String {
    let may = |forbidden: bool| if forbidden { "not_allowed" } else { "allowed" };
    format!(
        " (keepout (tracks {}) (vias {}) (pads {}) (copperpour {}) (footprints {}))",
        may(k.tracks),
        may(k.vias),
        may(k.pads),
        may(k.copper),
        may(k.footprints)
    )
}

fn effects(style: &TextStyle) -> String {
    let mut font = String::new();
    if let Some(face) = &style.face {
        let _ = write!(font, " (face {})", quote(face));
    }
    // Files give the height first.
    let _ = write!(font, " (size {} {})", length(style.size.1), length(style.size.0));
    if let Some(thickness) = style.thickness {
        let _ = write!(font, " (thickness {})", length(thickness));
    }
    for (on, word) in [(style.bold, " (bold yes)"), (style.italic, " (italic yes)")] {
        font.push_str(if on { word } else { "" });
    }
    let justify = justify(style).map_or(String::new(), |j| format!(" {j}"));
    format!("(effects (font{font}){justify})")
}
