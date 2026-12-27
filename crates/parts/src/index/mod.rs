//! What the libraries of a project hold, without the drawings.
//!
//! - this file: [`Index`] and what it says of a symbol and a footprint
//! - [`build`]: finds the libraries, and reads those that are new or have changed
//! - [`symbols`]: what the file of a symbol library says
//! - [`footprints`]: what a folder of footprints says
//! - [`keep`]: the file in which the index is kept from one start to the next

mod build;
pub(crate) mod footprints;
mod keep;
pub(crate) mod symbols;
#[cfg(test)]
mod tests;

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use ecad_model::SymbolDef;
use serde::{Deserialize, Serialize};

pub use build::read_index;

/// All libraries that a project can use, by name.
#[derive(Clone, Debug, Default)]
pub struct Index {
    pub symbols: Vec<SymbolLibrary>,
    pub footprints: Vec<FootprintLibrary>,
    /// What could not be read, in words for the user.
    pub notes: Vec<String>,
}

/// A file of symbols.
#[derive(Clone, Debug)]
pub struct SymbolLibrary {
    /// What the project calls it.
    pub name: Arc<str>,
    pub path: PathBuf,
    pub symbols: Arc<Vec<SymbolEntry>>,
    /// Those of them that are in no file yet.
    pub made: Vec<Arc<SymbolDef>>,
}

/// A folder of footprints.
#[derive(Clone, Debug)]
pub struct FootprintLibrary {
    /// What the project calls it.
    pub name: Arc<str>,
    pub path: PathBuf,
    pub footprints: Arc<Vec<FootprintEntry>>,
}

/// What a symbol says of itself, with what it takes over from the one it extends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SymbolEntry {
    pub name: Box<str>,
    pub description: Box<str>,
    pub keywords: Box<str>,
    /// Empty when there is none.
    pub datasheet: Box<str>,
    /// The footprint it names, as library and name. Often empty.
    pub footprint: Box<str>,
    /// Patterns for the names of footprints that suit it, with spaces between.
    pub filters: Box<str>,
    /// The letters that its parts are numbered with, such as `U`.
    pub reference: Box<str>,
    /// The numbers of all its pins, each once, with spaces between.
    pub pins: Box<str>,
    /// Whether it names a supply and is no part at all.
    pub is_power: bool,
    /// Where it is in its file, after those it extends.
    pub(crate) spans: Vec<Range<usize>>,
}

/// What a footprint says of itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FootprintEntry {
    pub name: Box<str>,
    pub description: Box<str>,
    pub tags: Box<str>,
    /// The numbers of all its pads, each once, with spaces between.
    pub pads: Box<str>,
}

/// Which symbol of an [`Index`]: the place of its library, and its place in that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SymbolPlace(pub usize, pub usize);

impl Index {
    /// The library and entry of a symbol.
    pub fn symbol(&self, place: SymbolPlace) -> Option<(&SymbolLibrary, &SymbolEntry)> {
        let library = self.symbols.get(place.0)?;
        Some((library, library.symbols.get(place.1)?))
    }

    /// Finds a symbol by its library and name, such as `Device:R`.
    pub fn find_symbol(&self, id: &str) -> Option<SymbolPlace> {
        let (library, name) = id.split_once(':')?;
        let at = self.symbols.iter().position(|l| &*l.name == library)?;
        let symbol = self.symbols[at].symbols.iter().position(|s| &*s.name == name)?;
        Some(SymbolPlace(at, symbol))
    }

    /// Finds a footprint by its library and name.
    pub fn find_footprint(&self, id: &str) -> Option<(&FootprintLibrary, &FootprintEntry)> {
        let (library, name) = id.split_once(':')?;
        let library = self.footprints.iter().find(|l| &*l.name == library)?;
        Some((library, library.footprints.iter().find(|f| &*f.name == name)?))
    }
}

impl SymbolLibrary {
    /// Library and name, as sheets and boards write it.
    pub fn id(&self, symbol: &SymbolEntry) -> String {
        format!("{}:{}", self.name, symbol.name)
    }
}

impl FootprintLibrary {
    /// Library and name, as sheets and boards write it.
    pub fn id(&self, footprint: &FootprintEntry) -> String {
        format!("{}:{}", self.name, footprint.name)
    }

    /// The file of a footprint.
    pub fn file(&self, footprint: &FootprintEntry) -> PathBuf {
        self.path.join(format!("{}.kicad_mod", footprint.name))
    }
}

/// Puts each of the words once into a line, in the order they first come.
fn each_once<T: AsRef<str>>(words: impl IntoIterator<Item = T>) -> Box<str> {
    let mut seen = std::collections::HashSet::new();
    let mut line = String::new();
    for word in words {
        let word = word.as_ref();
        if !word.is_empty() && seen.insert(word.to_owned()) {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    line.into()
}
