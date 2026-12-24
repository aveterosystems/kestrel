//! The drawings of symbols, in a sheet or in a library of their own.
//!
//! How symbols take over from others is ported from KiCad's `eeschema/lib_symbol.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ecad_model::{PinFunction, SymbolDef, UnitDef};

use super::pins::{pin_kind, pin_shape};
use super::reader::{DrawnIn, NEWER, Reader, STANDARD_PROPERTIES, with_slashes};
use crate::notes::Note;
use crate::values::{first_length, first_text, raw_arg, shared_text};
use crate::{Error, Node, SYMBOLS_VERSION, Tree};

pub struct LoadedSymbols {
    /// A symbol that extends another has the drawing of that one.
    pub symbols: Vec<SymbolDef>,
    pub tree: Tree,
    pub notes: Vec<Note>,
}

/// Reads a symbol library.
pub fn load_symbols(path: &Path) -> Result<LoadedSymbols, Error> {
    let text = std::fs::read(path).map_err(|e| Error::file(path, e))?;
    parse_symbols(text, path).map_err(|e| e.at(path))
}

/// Reads the text of a symbol library, or of a few symbols out of one. The library is called after `path`.
pub fn parse_symbols(text: Vec<u8>, path: &Path) -> Result<LoadedSymbols, Error> {
    let tree = Tree::parse(text)?;
    if tree.root().head() != b"kicad_symbol_lib" {
        return Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "symbol library",
        });
    }
    let library = path.file_stem().unwrap_or_default().to_string_lossy();
    let (symbols, notes) = read_symbols(&tree, &library);
    Ok(LoadedSymbols { symbols, tree, notes })
}

fn read_symbols(tree: &Tree, library: &str) -> (Vec<SymbolDef>, Vec<Note>) {
    let mut reader = Reader::new(tree);
    if tree.version() > SYMBOLS_VERSION {
        reader.notes.problem(NEWER, tree.root());
    }
    let mut symbols = reader.library(tree.root());
    for symbol in &mut symbols {
        symbol.id = format!("{library}:{}", symbol.id).into();
    }
    (symbols, reader.notes.finish(tree, 0))
}

/// A symbol as written, and the name of the one it extends.
type WrittenSymbol = (SymbolDef, Option<Arc<str>>);

impl<'a> Reader<'a> {
    /// The symbols of a library, with those that extend another filled in.
    pub fn library(&mut self, node: Node<'a>) -> Vec<SymbolDef> {
        let mut written: Vec<WrittenSymbol> = Vec::new();
        for word in node.args() {
            match word.head() {
                b"symbol" => written.push(self.symbol_def(word)),
                _ => self.notes.unknown(word),
            }
        }
        let names = written.iter().enumerate();
        let by_name: HashMap<_, _> = names.map(|(n, (symbol, _))| (symbol.id.clone(), n)).collect();
        (0..written.len())
            .map(|n| {
                let mut chain = self.chain_from(n, &written, &by_name, node).into_iter().rev();
                let base = chain.next().map_or_else(SymbolDef::default, |n| written[n].0.clone());
                chain.fold(base, |base, n| extended(base, &written[n].0))
            })
            .collect()
    }

    /// From a symbol up to the one it all rests on, which may not come round again.
    fn chain_from(
        &mut self,
        symbol: usize,
        written: &[WrittenSymbol],
        by_name: &HashMap<Arc<str>, usize>,
        node: Node<'a>,
    ) -> Vec<usize> {
        let mut chain = vec![symbol];
        let mut last = symbol;
        while let Some(above) = &written[last].1 {
            match by_name.get(above) {
                Some(above) if !chain.contains(above) => {
                    chain.push(*above);
                    last = *above;
                }
                _ => {
                    self.notes.problem("a symbol that extends one that is not there", node);
                    break;
                }
            }
        }
        chain
    }

    fn symbol_def(&mut self, node: Node<'a>) -> WrittenSymbol {
        let mut symbol = SymbolDef {
            id: with_slashes(&first_text(node)),
            show_pin_numbers: true,
            show_pin_names: true,
            // What KiCad takes when the file does not say.
            pin_name_offset: 508_000,
            in_bom: true,
            on_board: true,
            ..Default::default()
        };
        // Old files may have drawings outside any unit.
        let mut loose = empty_unit(0, 0);
        for word in node.args().skip(1) {
            match word.head() {
                b"arc" | b"bezier" | b"circle" | b"pin" | b"polyline" | b"rectangle" | b"text" | b"text_box" => {
                    self.drawing(word, &mut loose);
                    symbol.functions.extend(functions(word));
                }
                _ => self.symbol_def_word(word, &mut symbol),
            }
        }
        if loose != empty_unit(0, 0) {
            symbol.units.push(loose);
        }
        let extends = node.all("extends").last().and_then(|word| word.arg(0));
        (symbol, extends.map(|name| with_slashes(&name.text())))
    }

    fn symbol_def_word(&mut self, word: Node<'a>, symbol: &mut SymbolDef) {
        match word.word() {
            b"power" => {
                symbol.power = true;
                symbol.local = word.has("local");
            }
            b"pin_names" => {
                let offset = word.get("offset").and_then(first_length);
                symbol.pin_name_offset = offset.unwrap_or(symbol.pin_name_offset);
                symbol.show_pin_names = !hides(word);
            }
            b"pin_numbers" => symbol.show_pin_numbers = !hides(word),
            b"in_bom" => symbol.in_bom = word.is_on(),
            b"on_board" => symbol.on_board = word.is_on(),
            b"property" => symbol.properties.push(self.property(word, DrawnIn::Symbol)),
            // Read once the rest is known.
            b"extends" => {}
            b"symbol" => {
                symbol.units.extend(self.unit(word, &symbol.id));
                symbol.functions.extend(word.all("pin").flat_map(functions));
            }
            b"body_styles" => {
                if !word.has("demorgan") {
                    self.notes.left_out(word);
                }
            }
            b"duplicate_pin_numbers_are_jumpers" => symbol.same_numbers_join = word.is_on(),
            b"jumper_pin_groups" => {
                let numbers = |group: Node<'a>| group.children().map(shared_text).collect();
                symbol.joined_pins = word.args().filter(|group| group.is_list()).map(numbers).collect();
            }
            b"embedded_files" => self.notes.left_out(word),
            _ => self.flag(word),
        }
    }

    /// One unit in one style of body. Its name is that of the symbol with both numbers after it.
    fn unit(&mut self, node: Node<'a>, symbol: &str) -> Option<UnitDef> {
        let name = with_slashes(&first_text(node));
        let short = symbol.rsplit(':').next().unwrap_or(symbol);
        let numbers = name.strip_prefix(short).and_then(|n| n.strip_prefix('_'));
        let numbers = numbers.and_then(|numbers| {
            let (unit, body) = numbers.split_once('_')?;
            Some((unit.parse().ok()?, body.parse().ok()?))
        });
        let Some((unit, body)) = numbers else {
            self.notes.problem("a unit of a symbol without its number", node);
            return None;
        };
        let mut unit = empty_unit(unit, body);
        node.args().skip(1).for_each(|word| self.drawing(word, &mut unit));
        Some(unit)
    }

    fn drawing(&mut self, node: Node<'a>, unit: &mut UnitDef) {
        match node.head() {
            b"pin" => unit.pins.extend(self.pin(node)),
            // Tenths of a degree, unlike everywhere else.
            b"text" => unit.texts.extend(self.text(node, DrawnIn::Symbol, 0.1)),
            b"text_box" => self.text_box(node, DrawnIn::Symbol, &mut unit.shapes, &mut unit.texts),
            b"unit_name" => self.notes.left_out(node),
            b"arc" | b"bezier" | b"circle" | b"polyline" | b"rectangle" => {
                self.shape(node, DrawnIn::Symbol, &mut unit.shapes);
            }
            _ => self.notes.unknown(node),
        }
    }
}

/// `base` with the name of `own`, and with its properties where it has something to say.
fn extended(mut base: SymbolDef, own: &SymbolDef) -> SymbolDef {
    base.id = own.id.clone();
    for property in &own.properties {
        let is_standard = STANDARD_PROPERTIES.contains(&&*property.name);
        match base.properties.iter_mut().find(|b| b.name == property.name) {
            Some(_) if is_standard && property.text.text.is_empty() => {}
            Some(inherited) => *inherited = property.clone(),
            None => base.properties.push(property.clone()),
        }
    }
    base
}

fn empty_unit(unit: u32, body: u32) -> UnitDef {
    UnitDef {
        unit,
        body,
        ..Default::default()
    }
}

/// What else a pin can do.
fn functions(pin: Node<'_>) -> impl Iterator<Item = PinFunction> {
    let number = pin.get("number").map(first_text).unwrap_or_default();
    pin.all("alternate").filter_map(move |word| {
        Some(PinFunction {
            pin: number.clone(),
            name: first_text(word),
            kind: pin_kind(raw_arg(word, 1))?,
            shape: pin_shape(raw_arg(word, 2))?,
        })
    })
}

fn hides(node: Node) -> bool {
    node.args().any(|word| word.word() == b"hide" && word.is_on())
}
