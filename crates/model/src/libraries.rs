//! What a schematic can take its symbols and footprints from, and what the footprints of a board are
//! compared with.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::{Footprint, FootprintDetails, PadDetails, SymbolDef};

/// The libraries a schematic uses, as far as they could be read. A library that is not here is in
/// no list the project has.
#[derive(Clone, Debug, Default)]
pub struct Libraries {
    /// By the name of the library, with the symbols of it that the schematic uses.
    pub symbols: BTreeMap<Arc<str>, Library<SymbolDef>>,
    /// By the name of the library. Only the names of its footprints are known.
    pub footprints: BTreeMap<Arc<str>, Library<()>>,
}

#[derive(Clone, Debug)]
pub enum Library<T> {
    /// What it holds, by name.
    Read(BTreeMap<Arc<str>, T>),
    /// In the list, but switched off.
    Off,
    /// In the list, but not where the list says, which is here.
    Missing(String),
    /// Of a kind that cannot be read, so nobody knows what it holds.
    Unknown,
}

/// A footprint as its library has it, on the layers of the board that uses it.
#[derive(Clone, Debug)]
pub struct LibraryFootprint {
    pub footprint: Footprint,
    pub details: FootprintDetails,
    /// By the [`Source`](crate::Source) of the pad in the library's file.
    pub pads: HashMap<u32, PadDetails>,
    /// Texts that may turn upside down, as in [`Board::free_texts`](crate::Board::free_texts).
    pub free_texts: HashSet<u32>,
    /// The file it was read from.
    pub text: Arc<str>,
}

/// What the libraries have for the footprints of a board.
#[derive(Clone, Debug, Default)]
pub struct LibraryFootprints {
    /// By library and name, as in [`Footprint::library`]: what the library has under that name, or why there is
    /// nothing. One that is not here could not be looked for.
    pub by_name: HashMap<Arc<str>, Result<Arc<LibraryFootprint>, Arc<str>>>,
    /// The names of libraries of a kind that cannot be read, so that nobody knows what they hold.
    pub unread: Vec<Arc<str>>,
}
