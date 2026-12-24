//! What a schematic can take its symbols and footprints from.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::SymbolDef;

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
