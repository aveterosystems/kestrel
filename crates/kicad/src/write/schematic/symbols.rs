//! Symbols on a sheet.
//!
//! The words and their order are ported from KiCad's `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;

use super::super::fragment::Fragment;
use super::UNSAVED;
use super::looks::put;
use super::sheet::SheetWriter;
use super::uses::{Use, drawing_of};
use crate::values::first_text;
use crate::{Error, Node, Tree, length, number, quote};

fn mirror(mirror: Mirror) -> Option<&'static str> {
    match mirror {
        Mirror::None => None,
        Mirror::X => Some("(mirror x)"),
        Mirror::Y => Some("(mirror y)"),
    }
}

fn yes(on: bool) -> &'static str {
    if on { "yes" } else { "no" }
}

/// What a symbol has a word of its own for.
fn flags(s: &Symbol) -> [(&'static str, bool); 4] {
    [
        ("in_bom", s.in_bom),
        ("on_board", s.on_board),
        ("in_pos_files", s.in_positions),
        ("dnp", s.do_not_fit),
    ]
}

/// What stands in front of the fields, in order.
const BEFORE_FIELDS: [&str; 14] = [
    "lib_name",
    "lib_id",
    "at",
    "mirror",
    "unit",
    "convert",
    "body_style",
    "exclude_from_sim",
    "in_bom",
    "on_board",
    "in_pos_files",
    "dnp",
    "fields_autoplaced",
    "uuid",
];

/// Where a list goes that comes just before `name`.
fn before(name: &str) -> &'static [&'static str] {
    let at = BEFORE_FIELDS
        .iter()
        .position(|n| *n == name)
        .unwrap_or(BEFORE_FIELDS.len());
    &BEFORE_FIELDS[..at]
}

impl SheetWriter<'_> {
    /// `library` is what the drawing is called in the file, and `name` makes names for the pins.
    pub fn symbol(&self, s: &Symbol, name: &mut dyn FnMut() -> String) -> Result<String, Error> {
        let words = self.words;
        let def = drawing_of(self.new, s)?;
        let mut out = String::from("(symbol");
        if let Some(own) = def.as_ref().filter(|def| def.id != s.id) {
            out += &format!(" (lib_name {})", quote(&own.id));
        }
        let (x, y, angle) = (length(s.place.at.x), length(s.place.at.y), number(s.place.angle));
        out += &format!(" (lib_id {}) (at {x} {y} {angle})", quote(&s.id));
        out += &mirror(s.mirror).map_or(String::new(), |m| format!(" {m}"));
        out += &format!(" (unit {})", s.unit);
        if s.body != 1 || words.body() == "body_style" {
            out += &format!(" ({} {})", words.body(), s.body);
        }
        out += &words.flag(
            "exclude_from_sim",
            def.as_ref().is_some_and(|def| is_not_simulated(def)),
        );
        out += &flags(s).map(|(name, on)| words.flag(name, on)).concat();
        out += &format!(" {}", words.uuid(&s.uuid));
        for (n, field) in s.properties.iter().enumerate() {
            out += &format!(" {}", words.field(field, Some(s), n));
        }
        let chosen = self.chosen(self.new, def.as_deref());
        for pin in pin_numbers(s, def.as_deref()) {
            let function = chosen.iter().find(|(number, _)| *number == pin);
            let function = function.map_or(String::new(), |(_, f)| format!(" (alternate {})", quote(f)));
            out += &format!(" (pin {} {}{function})", quote(&pin), words.uuid(&name()));
        }
        if words.has_instances() || !self.top_lists_symbols() {
            let uses: Vec<Use> = s.instances.iter().map(Use::of_symbol).collect();
            out += &format!(" {}", self.uses(&uses));
        }
        Ok(out + ")")
    }

    pub fn change_symbol(
        &self,
        f: &mut Fragment,
        node: Node,
        (was_on, old): (&Sheet, &Symbol),
        new: &Symbol,
        is_copy: bool,
    ) -> Result<(), Error> {
        let (was, is) = (drawing_of(was_on, old)?, drawing_of(self.new, new)?);
        self.change_library(f, node, (old, was.as_deref()), (new, is.as_deref()))?;
        let at = node.all("at").last().ok_or(UNSAVED)?;
        f.point(at, new.place.at)?;
        if old.place.angle != new.place.angle {
            f.angle(at, new.place.angle)?;
        }
        if old.mirror != new.mirror {
            put(f, node, "mirror", before("mirror"), mirror(new.mirror))?;
        }
        if old.unit != new.unit {
            put(f, node, "unit", before("unit"), Some(&format!("(unit {})", new.unit)))?;
        }
        if old.body != new.body {
            let name = if node.get("convert").is_some() {
                "convert"
            } else {
                self.words.body()
            };
            put(f, node, name, before(name), Some(&format!("({name} {})", new.body)))?;
        }
        for ((name, was), (_, is)) in flags(old).into_iter().zip(flags(new)) {
            if was != is {
                put(f, node, name, before(name), Some(&format!("({name} {})", yes(is))))?;
            }
        }
        if fields_moved(old, new) {
            // KiCad would put them back where it likes them.
            put(f, node, "fields_autoplaced", &[], None)?;
        }
        let symbols = (Some(old), Some(new));
        self.words
            .change_fields(f, node, (&old.properties, &new.properties), symbols)?;
        self.change_functions(
            f,
            node,
            self.chosen(was_on, was.as_deref()),
            self.chosen(self.new, is.as_deref()),
        )?;
        self.change_values(f, node, old, new)?;
        let uses = |s: &Symbol| s.instances.iter().map(Use::of_symbol).collect::<Vec<_>>();
        // In an older file the lists of the top sheet say it instead.
        if node.get("instances").is_some() || self.words.has_instances() || !self.top_lists_symbols() {
            self.change_uses(f, node, (&uses(old), &uses(new)), is_copy)?;
        }
        Ok(())
    }

    fn change_library(
        &self,
        f: &mut Fragment,
        node: Node,
        (old, was): (&Symbol, Option<&SymbolDef>),
        (new, is): (&Symbol, Option<&SymbolDef>),
    ) -> Result<(), Error> {
        if old.id != new.id {
            put(
                f,
                node,
                "lib_id",
                &["lib_name"],
                Some(&format!("(lib_id {})", quote(&new.id))),
            )?;
        }
        let own = |s: &Symbol, def: Option<&SymbolDef>| def.map(|d| d.id.clone()).filter(|id| *id != s.id);
        let (was, is) = (own(old, was), own(new, is));
        if was != is {
            let text = is.map(|name| format!("(lib_name {})", quote(&name)));
            put(f, node, "lib_name", &[], text.as_deref())?;
        }
        Ok(())
    }

    /// The functions chosen for the pins of a symbol with the drawing `def`.
    fn chosen(&self, sheet: &Sheet, def: Option<&SymbolDef>) -> Vec<(Arc<str>, Arc<str>)> {
        let plain = def.and_then(|def| sheet.library.get(def.plain?));
        def.zip(plain)
            .map(|(def, plain)| def.chosen_functions(plain))
            .unwrap_or_default()
    }

    fn change_functions(
        &self,
        f: &mut Fragment,
        node: Node,
        old: Vec<(Arc<str>, Arc<str>)>,
        new: Vec<(Arc<str>, Arc<str>)>,
    ) -> Result<(), Error> {
        if old == new {
            return Ok(());
        }
        let numbers: BTreeSet<&Arc<str>> = old.iter().chain(&new).map(|(number, _)| number).collect();
        for number in numbers {
            let chosen = new.iter().find(|(n, _)| n == number);
            let text = chosen.map(|(_, function)| format!("(alternate {})", quote(function)));
            match node.all("pin").find(|pin| first_text(*pin) == *number) {
                Some(pin) => put(f, pin, "alternate", &["uuid"], text.as_deref())?,
                None => {
                    if let Some(text) = text {
                        f.insert(node, &["property", "pin"], &format!("(pin {} {text})", quote(number)))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Files of a time between two versions repeat the value and footprint for every use, and those count.
    fn change_values(&self, f: &mut Fragment, node: Node, old: &Symbol, new: &Symbol) -> Result<(), Error> {
        for (field, name) in [("Value", "value"), ("Footprint", "footprint")] {
            let value = super::fields::value_of(&new.properties, field);
            if super::fields::value_of(&old.properties, field) == value {
                continue;
            }
            let projects = node.get("instances").into_iter().flat_map(|i| i.all("project"));
            for said in projects.flat_map(|p| p.all("path")).filter_map(|path| path.get(name)) {
                f.replace(said.arg(0).ok_or(UNSAVED)?, &quote(&value))?;
            }
        }
        Ok(())
    }
}

/// Whether a field is somewhere else in its symbol than it was.
fn fields_moved(old: &Symbol, new: &Symbol) -> bool {
    let place = |s: &Symbol, field: &SchProperty| s.unapply(field.text.at);
    old.properties.iter().any(|was| {
        let is = new.properties.iter().find(|is| is.text.src == was.text.src);
        is.is_some_and(|is| place(old, was) != place(new, is))
    })
}

/// Whether a library keeps a part out of simulations, which a new symbol takes over.
fn is_not_simulated(def: &SymbolDef) -> bool {
    let written = def.written.as_ref().map(|w| Tree::parse(w.text.as_bytes().to_vec()));
    let is_out = |tree: Tree| tree.root().get("exclude_from_sim").is_some_and(Node::is_on);
    written.and_then(Result::ok).is_some_and(is_out)
}

/// The numbers of the pins that the body of a symbol has in all its units, since KiCad gives each of them a uuid.
fn pin_numbers(s: &Symbol, def: Option<&SymbolDef>) -> Vec<Arc<str>> {
    let units = def.into_iter().flat_map(|d| &d.units);
    let here = units.filter(|u| u.body == 0 || u.body == s.body);
    let mut numbers: Vec<Arc<str>> = here.flat_map(|u| u.pins.iter().map(|p| p.number.clone())).collect();
    numbers.sort();
    numbers
}
