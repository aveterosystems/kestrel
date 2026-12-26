//! New text for the parts of a symbol in a library: the symbol as a whole, its units, pins, drawings and texts.
//!
//! The words and their order are ported from `SCH_IO_KICAD_SEXPR_LIB_CACHE::SaveSymbol` and the functions it calls in
//! KiCad's `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_lib_cache.cpp`. Copyright (C) 2020 CERN. Copyright The
//! KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
//!
//! Symbol files have y pointing up, so every place is turned over on the way out.

use ecad_model::*;

use super::drawings::outline;
use super::looks::{fill, stroke};
use super::words::Words;
use crate::{Error, length, number, quote};

/// What KiCad takes as the offset of pin names when a file does not say.
pub(super) const USUAL_NAME_OFFSET: Nm = 508_000;

/// The place in the file of a place in the model.
pub(super) fn in_file(p: Point) -> Point {
    Point::new(p.x, -p.y)
}

/// A field with its place as the file has it.
pub(super) fn field_in_file(field: &SchProperty) -> SchProperty {
    let mut field = field.clone();
    field.text.at = in_file(field.text.at);
    field
}

impl Words {
    /// A whole symbol called `name`, or one that extends `base` and so holds only its fields.
    pub(super) fn symbol(self, s: &SymbolDef, name: &str, base: Option<&str>) -> Result<String, Error> {
        let mut out = format!("(symbol {}", quote(name));
        match base {
            Some(base) => out += &format!(" (extends {})", quote(base)),
            None => out += &self.flags(s),
        }
        for (n, field) in s.properties.iter().enumerate() {
            out += &format!(" {}", self.field(&field_in_file(field), None, n));
        }
        if base.is_none() {
            for drawn in &s.units {
                out += &format!(" {}", self.unit(drawn, name, &s.functions, &[])?);
            }
        }
        if self.version >= 20240620 {
            out += " (embedded_fonts no)";
        }
        Ok(out + ")")
    }

    /// What the symbol says of itself before its fields.
    fn flags(self, s: &SymbolDef) -> String {
        let mut out = String::new();
        out += &self.power(s).map_or(String::new(), |p| format!(" {p}"));
        out += &self.body_styles(s).map_or(String::new(), |p| format!(" {p}"));
        out += &self.pin_numbers(s).map_or(String::new(), |p| format!(" {p}"));
        out += &self.pin_names(s).map_or(String::new(), |p| format!(" {p}"));
        out += &self.flag("exclude_from_sim", false);
        out += &format!(" {} {}", on_off("in_bom", s.in_bom), on_off("on_board", s.on_board));
        out += &self.flag("in_pos_files", true);
        if self.version >= 20250324 {
            out += &format!(" {}", on_off("duplicate_pin_numbers_are_jumpers", s.same_numbers_join));
        }
        out
    }

    pub(super) fn power(self, s: &SymbolDef) -> Option<String> {
        let reach = if s.local { "local" } else { "global" };
        s.power.then(|| match self.version >= 20250227 {
            true => format!("(power {reach})"),
            false => "(power)".into(),
        })
    }

    /// Said from KiCad 10 on of a symbol with De Morgan's alternate body style.
    pub(super) fn body_styles(self, s: &SymbolDef) -> Option<String> {
        let has = s.units.iter().any(|u| u.body == 2);
        (has && self.version >= 20250827).then(|| "(body_styles demorgan)".into())
    }

    pub(super) fn pin_numbers(self, s: &SymbolDef) -> Option<String> {
        (!s.show_pin_numbers).then(|| format!("(pin_numbers {})", self.hide()))
    }

    pub(super) fn pin_names(self, s: &SymbolDef) -> Option<String> {
        let offset =
            (s.pin_name_offset != USUAL_NAME_OFFSET).then(|| format!(" (offset {})", length(s.pin_name_offset)));
        let hide = (!s.show_pin_names).then(|| format!(" {}", self.hide()));
        (offset.is_some() || hide.is_some())
            .then(|| format!("(pin_names{}{})", offset.unwrap_or_default(), hide.unwrap_or_default()))
    }

    /// One unit in one body style, with `kept` written as it was, such as the name of the unit.
    pub(super) fn unit(
        self,
        drawn: &UnitDef,
        symbol: &str,
        functions: &[PinFunction],
        kept: &[String],
    ) -> Result<String, Error> {
        let mut out = format!("(symbol {}", quote(&format!("{symbol}_{}_{}", drawn.unit, drawn.body)));
        for text in kept {
            out += &format!(" {text}");
        }
        for group in drawn_groups(&drawn.shapes) {
            for text in self.shapes(&group)? {
                out += &format!(" {text}");
            }
        }
        for text in &drawn.texts {
            out += &format!(" {}", self.text(text));
        }
        for pin in &drawn.pins {
            out += &format!(" {}", self.pin(pin, functions));
        }
        Ok(out + ")")
    }

    /// The text of shapes that were one in the file, or of each by itself when they do not join any more.
    pub(super) fn shapes(self, group: &[&SchShape]) -> Result<Vec<String>, Error> {
        let turned: Vec<SchShape> = group
            .iter()
            .map(|s| {
                let mut s = (*s).clone();
                s.kind.each_point(|p| *p = in_file(*p));
                s
            })
            .collect();
        let refs: Vec<&SchShape> = turned.iter().collect();
        if let Some(text) = shape(&refs) {
            return Ok(vec![text]);
        }
        refs.iter().map(|s| shape(&[s]).ok_or(super::UNSAVED)).collect()
    }

    /// A text of the drawing. Its angle is in tenths of a degree, unlike everywhere else.
    pub(super) fn text(self, t: &SchText) -> String {
        let at = in_file(t.at);
        let place = format!("(at {} {} {})", length(at.x), length(at.y), number(t.angle * 10.0));
        let effects = self.effects(&t.style, !t.visible);
        format!("(text {} {place} {effects})", quote(&self.value(&t.text)))
    }

    /// A pin, with the other functions of its number.
    pub(super) fn pin(self, pin: &PinDef, functions: &[PinFunction]) -> String {
        let at = in_file(pin.at);
        let mut out = format!(
            "(pin {} {} (at {} {} {}) (length {})",
            kind_word(pin.kind),
            shape_word(pin.shape),
            length(at.x),
            length(at.y),
            number(pin.angle),
            length(pin.length)
        );
        if !pin.visible {
            out += &format!(" {}", self.hide());
        }
        for (word, text, size) in [
            ("name", &pin.name, pin.name_size),
            ("number", &pin.number, pin.number_size),
        ] {
            let size = length(size);
            out += &format!(
                " ({word} {} (effects (font (size {size} {size}))))",
                quote(&self.value(text))
            );
        }
        for f in functions.iter().filter(|f| f.pin == pin.number) {
            out += &format!(
                " (alternate {} {} {})",
                quote(&f.name),
                kind_word(f.kind),
                shape_word(f.shape)
            );
        }
        out + ")"
    }
}

fn shape(group: &[&SchShape]) -> Option<String> {
    let first = group.first()?;
    let (word, lists) = outline(group)?;
    let lists: String = lists.into_iter().map(|(_, text)| format!(" {text}")).collect();
    let line = stroke(first.width, first.style, first.colour, "default");
    Some(format!("({word}{lists} {line} {})", fill(first.fill)))
}

/// Shapes that came from one list of the file stand together; new ones each by themselves.
pub(super) fn drawn_groups(shapes: &[SchShape]) -> Vec<Vec<&SchShape>> {
    let mut groups: Vec<Vec<&SchShape>> = vec![];
    for shape in shapes {
        match groups.last_mut() {
            Some(last) if shape.src.is_some() && last[0].src == shape.src => last.push(shape),
            _ => groups.push(vec![shape]),
        }
    }
    groups
}

fn on_off(name: &str, on: bool) -> String {
    format!("({name} {})", if on { "yes" } else { "no" })
}

/// The word for what a pin does.
pub(super) fn kind_word(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Input => "input",
        PinKind::Output => "output",
        PinKind::Bidirectional => "bidirectional",
        PinKind::TriState => "tri_state",
        PinKind::Passive => "passive",
        PinKind::Free => "free",
        PinKind::Unspecified => "unspecified",
        PinKind::PowerIn => "power_in",
        PinKind::PowerOut => "power_out",
        PinKind::OpenCollector => "open_collector",
        PinKind::OpenEmitter => "open_emitter",
        PinKind::NoConnect => "no_connect",
    }
}

/// The word for how a pin is drawn.
pub(super) fn shape_word(shape: PinShape) -> &'static str {
    match shape {
        PinShape::Line => "line",
        PinShape::Inverted => "inverted",
        PinShape::Clock => "clock",
        PinShape::InvertedClock => "inverted_clock",
        PinShape::InputLow => "input_low",
        PinShape::ClockLow => "clock_low",
        PinShape::OutputLow => "output_low",
        PinShape::EdgeClockHigh => "edge_clock_high",
        PinShape::NonLogic => "non_logic",
    }
}
