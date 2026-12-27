//! Reading one symbol out of a library, which can be many megabytes long.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use ecad_kicad::{Error, LoadedSymbols, load_symbols, parse_symbols};
use ecad_model::SymbolDef;

use crate::{SymbolEntry, SymbolLibrary};

/// Reads a symbol with its drawing and its text, named after its library and itself.
pub fn read_symbol(library: &SymbolLibrary, symbol: &SymbolEntry) -> Result<SymbolDef, Error> {
    let is_it = |made: &&Arc<SymbolDef>| made.id.split_once(':').is_some_and(|(_, name)| name == &*symbol.name);
    if let Some(made) = library.made.iter().find(is_it) {
        return Ok(SymbolDef::clone(made));
    }
    // The file may have changed since the index was made, and then all of it is read.
    let mut read = match excerpt(&library.path, &symbol.spans).and_then(|text| parse_symbols(text, &library.path).ok())
    {
        Some(few) if place(&few, symbol).is_some() => few,
        _ => load_symbols(&library.path)?,
    };
    let n = place(&read, symbol).ok_or(Error::Edit("The library no longer has this symbol."))?;
    let id = library.id(symbol);
    read.symbols[n].id = id.into();
    read.with_text(n)
}

fn place(loaded: &LoadedSymbols, symbol: &SymbolEntry) -> Option<usize> {
    let is_it = |id: &str| id.split_once(':').is_some_and(|(_, name)| name == &*symbol.name);
    loaded.symbols.iter().position(|read| is_it(&read.id))
}

/// A library of only these pieces of a file.
fn excerpt(path: &Path, spans: &[Range<usize>]) -> Option<Vec<u8>> {
    // The first lines say the version, which decides how the rest is read.
    const START: usize = 200;
    let mut file = File::open(path).ok()?;
    let first = spans.iter().map(|span| span.start).min()?;
    let mut text = vec![0; first.min(START)];
    file.read_exact(&mut text).ok()?;
    if let Some(at) = text.windows(7).position(|word| word == b"(symbol") {
        text.truncate(at);
    }
    for span in spans {
        let from = text.len();
        text.resize(from + span.len(), 0);
        file.seek(SeekFrom::Start(span.start as u64)).ok()?;
        file.read_exact(&mut text[from..]).ok()?;
        text.push(b'\n');
    }
    text.push(b')');
    Some(text)
}
