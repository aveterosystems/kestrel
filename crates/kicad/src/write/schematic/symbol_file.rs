//! A symbol of a library written back into the library's file, changing as little of it as possible.
//!
//! The other symbols stay as they are, byte for byte. In the symbol itself a field, a flag or a unit is only written
//! anew when it changed, and inside a changed unit what did not change keeps its text. A symbol that extends another
//! holds only its fields, so only those are written for it.

use std::path::Path;

use ecad_model::*;

use super::super::fragment::Fragment;
use super::UNSAVED;
use super::looks::put;
use super::symbol_parts::{drawn_groups, field_in_file};
use super::words::Words;
use crate::schematic::{parse_symbols, with_slashes};
use crate::values::first_text;
use crate::{Error, Node, SYMBOLS_VERSION, Tree, quote};

/// The library `library` with the symbol that was called `old` there written as `edited`, or with `edited` added
/// when `old` is `None`. A new symbol that extends `base` holds only its fields. Its `src` numbers are those
/// [`crate::parse_symbols`] gave for `library`.
pub fn write_library_symbol(
    library: &str,
    old: Option<&str>,
    edited: &SymbolDef,
    base: Option<&str>,
) -> Result<String, Error> {
    let tree = Tree::parse(library.as_bytes().to_vec())?;
    if tree.root().head() != b"kicad_symbol_lib" {
        return Err(Error::Edit("the file isn't a symbol library"));
    }
    let words = Words::of_library(&tree);
    let name = short_name(&edited.id);
    let taken = symbol_node(&tree, name).filter(|_| old != Some(name));
    if taken.is_some() {
        return Err(Error::Edit("the library already has a symbol with that name"));
    }
    let mut out = tree.clone();
    let Some(old) = old else {
        let text = words.symbol(edited, name, base)?;
        let root = tree.root();
        let before = root
            .all("symbol")
            .filter(|s| symbol_name(*s).as_deref() < Some(name))
            .last();
        let place = before.or_else(|| root.args().filter(|n| n.head() != b"symbol").last());
        out.insert(root.id(), place.map(|n| n.id()), &text)?;
        return finished(out);
    };
    let node = symbol_node(&tree, old).ok_or(Error::Edit("that symbol isn't in the library"))?;
    let was = old_symbol(library, old)?;
    if was == *edited {
        return Ok(library.to_owned());
    }
    let mut f = Fragment::of(&tree, node)?;
    let derived = node.get("extends").is_some();
    if !derived {
        words.change_flags(&mut f, node, &was, edited)?;
        words.change_units(&tree, &mut f, node, (&was, edited), name)?;
    }
    words.change_symbol_fields(&mut f, node, &was, edited)?;
    if old != name {
        f.replace(node.arg(0).ok_or(UNSAVED)?, &quote(name))?;
    }
    out.edit(node.span(), f.finish()?)?;
    finished(out)
}

/// The file of a library with no symbols in it yet, as KiCad 10 writes one.
pub fn new_symbol_library() -> String {
    format!(
        "(kicad_symbol_lib\n\t(version {SYMBOLS_VERSION})\n\t(generator \"kicad_symbol_editor\")\n\t(generator_version \"10.0\")\n)\n"
    )
}

/// The name of a symbol without that of its library.
fn short_name(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, name)| name)
}

fn symbol_name(node: Node) -> Option<String> {
    node.arg(0).map(|_| with_slashes(&first_text(node)).to_string())
}

fn symbol_node<'a>(tree: &'a Tree, name: &str) -> Option<Node<'a>> {
    tree.root()
        .all("symbol")
        .find(|s| symbol_name(*s).as_deref() == Some(name))
}

/// The symbol as the file has it, under the id the editor gives it.
fn old_symbol(library: &str, name: &str) -> Result<SymbolDef, Error> {
    let read = parse_symbols(library.as_bytes().to_vec(), Path::new("library.kicad_sym"))?;
    let found = read.symbols.into_iter().find(|s| short_name(&s.id) == name);
    let mut was = found.ok_or(Error::Edit("that symbol isn't in the library"))?;
    was.id = format!("library:{name}").into();
    Ok(was)
}

fn finished(tree: Tree) -> Result<String, Error> {
    String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| UNSAVED)
}

impl Words {
    fn change_flags(self, f: &mut Fragment, node: Node, was: &SymbolDef, is: &SymbolDef) -> Result<(), Error> {
        if (was.power, was.local) != (is.power, is.local) {
            put(f, node, "power", &["extends"], self.power(is).as_deref())?;
        }
        if self.body_styles(was) != self.body_styles(is) {
            put(f, node, "body_styles", &["power"], self.body_styles(is).as_deref())?;
        }
        if was.show_pin_numbers != is.show_pin_numbers {
            put(
                f,
                node,
                "pin_numbers",
                &["power", "body_styles"],
                self.pin_numbers(is).as_deref(),
            )?;
        }
        if (was.show_pin_names, was.pin_name_offset) != (is.show_pin_names, is.pin_name_offset) {
            let after = ["power", "body_styles", "pin_numbers"];
            put(f, node, "pin_names", &after, self.pin_names(is).as_deref())?;
        }
        let before = ["power", "body_styles", "pin_numbers", "pin_names", "exclude_from_sim"];
        for (name, old, new) in [
            ("in_bom", was.in_bom, is.in_bom),
            ("on_board", was.on_board, is.on_board),
        ] {
            if old != new {
                let text = format!("({name} {})", if new { "yes" } else { "no" });
                put(f, node, name, &[&before[..], &["in_bom"]].concat(), Some(&text))?;
            }
        }
        Ok(())
    }

    /// The fields as files have them. One that extends another holds only the fields it changes, so a field it takes
    /// over goes in once it is changed.
    fn change_symbol_fields(self, f: &mut Fragment, node: Node, was: &SymbolDef, is: &SymbolDef) -> Result<(), Error> {
        let own: Vec<u32> = node.all("property").map(|p| p.id()).collect();
        let is_own = |field: &SchProperty| field.text.src.is_some_and(|src| own.contains(&src));
        let old: Vec<SchProperty> = was.properties.iter().filter(|p| is_own(p)).map(field_in_file).collect();
        let new: Vec<SchProperty> = is
            .properties
            .iter()
            .filter(|p| is_own(p) || !was.properties.contains(p))
            .map(|p| {
                let mut p = field_in_file(p);
                p.text.src = p.text.src.filter(|src| own.contains(src));
                p
            })
            .collect();
        self.change_fields(f, node, (&old, &new), (None, None))
    }

    /// Writes anew the units that changed, adds the new ones and takes out those that are gone.
    fn change_units(
        self,
        tree: &Tree,
        f: &mut Fragment,
        node: Node,
        (was, is): (&SymbolDef, &SymbolDef),
        name: &str,
    ) -> Result<(), Error> {
        let nodes: Vec<Node> = node.all("symbol").collect();
        let node_of = |u: &UnitDef| {
            nodes
                .iter()
                .copied()
                .find(|n| unit_numbers(*n) == Some((u.unit, u.body)))
        };
        let same = |a: &UnitDef, b: &UnitDef| (a.unit, a.body) == (b.unit, b.body);
        for old in &was.units {
            // Drawings outside any unit come from files older than KiCad 6, which are not written here.
            let old_node = node_of(old).ok_or(UNSAVED)?;
            if !is.units.iter().any(|u| same(u, old)) {
                f.remove(old_node)?;
            }
        }
        for new in &is.units {
            let old = was.units.iter().find(|u| same(u, new));
            match old.zip(old.and_then(node_of)) {
                Some((old, at)) if old == new && functions(was, old) == functions(is, new) => {
                    let unit_name = format!("{name}_{}_{}", new.unit, new.body);
                    f.replace(at.arg(0).ok_or(UNSAVED)?, &quote(&unit_name))?;
                }
                Some((old, at)) => {
                    let text = self.rebuilt_unit(tree, at, (old, new), (was, is), name)?;
                    f.replace(at, &text)?;
                }
                None => {
                    let text = self.unit(new, name, &is.functions, &[])?;
                    let last = node.all("symbol").last().or_else(|| node.all("property").last());
                    f.insert_after(node, last, &text)?;
                }
            }
        }
        Ok(())
    }

    /// A unit written anew, where what did not change keeps the text it has in the file.
    fn rebuilt_unit(
        self,
        tree: &Tree,
        at: Node,
        (old, new): (&UnitDef, &UnitDef),
        (was, is): (&SymbolDef, &SymbolDef),
        name: &str,
    ) -> Result<String, Error> {
        let text_of = |n: Node| String::from_utf8_lossy(&tree.text[n.span()]).into_owned();
        let kept: Vec<String> = at.args().filter(|n| n.head() == b"unit_name").map(text_of).collect();
        let mut out = format!("(symbol {}", quote(&format!("{name}_{}_{}", new.unit, new.body)));
        for text in kept {
            out += &format!(" {text}");
        }
        let old_groups = drawn_groups(&old.shapes);
        for group in drawn_groups(&new.shapes) {
            let unchanged = group[0].src.filter(|_| old_groups.contains(&group));
            match unchanged.and_then(|src| tree.node(src)) {
                Some(n) => out += &format!(" {}", text_of(n)),
                None => self.shapes(&group)?.iter().for_each(|t| out += &format!(" {t}")),
            }
        }
        for text in &new.texts {
            let unchanged = text.src.filter(|_| old.texts.contains(text));
            match unchanged.and_then(|src| tree.node(src)) {
                Some(n) => out += &format!(" {}", text_of(n)),
                None => out += &format!(" {}", self.text(text)),
            }
        }
        // Pins have no number of their own in the model, so they are matched with the file's in order.
        let pin_nodes: Vec<Node> = at.all("pin").filter(|p| p.get("at").is_some()).collect();
        let mut free: Vec<(&PinDef, Node)> = old.pins.iter().zip(pin_nodes).collect();
        for pin in &new.pins {
            let same_functions = |p: &PinDef| pin_functions(was, &p.number) == pin_functions(is, &pin.number);
            match free.iter().position(|(p, _)| *p == pin && same_functions(p)) {
                Some(n) => out += &format!(" {}", text_of(free.remove(n).1)),
                None => out += &format!(" {}", self.pin(pin, &is.functions)),
            }
        }
        Ok(out + ")")
    }
}

/// The unit and body style a unit's list stands for, from its name such as `R_1_1`.
fn unit_numbers(node: Node) -> Option<(u32, u32)> {
    let name = first_text(node);
    let mut numbers = name.rsplitn(3, '_');
    let body = numbers.next()?.parse().ok()?;
    Some((numbers.next()?.parse().ok()?, body))
}

/// The other functions of the pins of a unit.
fn functions<'a>(s: &'a SymbolDef, unit: &UnitDef) -> Vec<&'a PinFunction> {
    unit.pins.iter().flat_map(|p| pin_functions(s, &p.number)).collect()
}

fn pin_functions<'a>(s: &'a SymbolDef, number: &str) -> Vec<&'a PinFunction> {
    s.functions.iter().filter(|f| &*f.pin == number).collect()
}
