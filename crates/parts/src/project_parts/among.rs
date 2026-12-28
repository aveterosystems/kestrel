//! Finding parts that are in no file yet among what the libraries hold, so that the search, the board and the checks
//! see them as they will be.

use std::{collections::BTreeMap, path::Path, sync::Arc};

use ecad_kicad::parse_footprint;
use ecad_model::{Layer, Libraries, Library, LibraryFootprints, SymbolDef};

use super::{MadeBody, MadeParts};
use crate::{FootprintLibrary, Index, SymbolLibrary};

impl MadeParts {
    /// An index with these too, in the project's library if it has one.
    pub(crate) fn added_to(&self, index: &Index) -> Index {
        let mut index = index.clone();
        for part in &self.0 {
            match &part.body {
                MadeBody::Symbol(symbol, entry) => {
                    let library = symbols_of(&mut index);
                    Arc::make_mut(&mut library.symbols).push((**entry).clone());
                    library.made.push(symbol.clone());
                }
                MadeBody::Footprint(_, entry) => {
                    let known = Arc::make_mut(&mut footprints_of(&mut index).footprints);
                    known.retain(|other| other.name != entry.name);
                    known.push((**entry).clone());
                }
            }
        }
        index
    }

    /// Adds those of the footprints in `names` that are among these, for a board with these layers.
    pub fn add_footprints(&self, found: &mut LibraryFootprints, layers: &Arc<Vec<Layer>>, names: &[Arc<str>]) {
        for id in names {
            let Some(MadeBody::Footprint(made, _)) = self.find(id, false).map(|part| &part.body) else {
                continue;
            };
            let text = made.text.as_bytes().to_vec();
            let read = parse_footprint(text, Path::new(&**id), layers).map(Arc::new);
            found
                .by_name
                .insert(id.clone(), read.map_err(|why| why.to_string().into()));
        }
    }

    /// Adds these to the libraries that a schematic is checked against.
    pub fn add_libraries(&self, libraries: &mut Libraries) {
        for part in &self.0 {
            match &part.body {
                MadeBody::Symbol(symbol, _) => add(&mut libraries.symbols, &part.name, SymbolDef::clone(symbol)),
                MadeBody::Footprint(..) => add(&mut libraries.footprints, &part.name, ()),
            }
        }
    }
}

fn symbols_of(index: &mut Index) -> &mut SymbolLibrary {
    let at = index
        .symbols
        .iter()
        .position(|library| &*library.name == MadeParts::LIBRARY);
    let at = at.unwrap_or_else(|| {
        index.symbols.push(SymbolLibrary {
            name: MadeParts::LIBRARY.into(),
            path: "".into(),
            symbols: Arc::default(),
            made: vec![],
        });
        index.symbols.len() - 1
    });
    &mut index.symbols[at]
}

fn footprints_of(index: &mut Index) -> &mut FootprintLibrary {
    let at = index
        .footprints
        .iter()
        .position(|library| &*library.name == MadeParts::LIBRARY);
    let at = at.unwrap_or_else(|| {
        index.footprints.push(FootprintLibrary {
            name: MadeParts::LIBRARY.into(),
            path: "".into(),
            footprints: Arc::default(),
        });
        index.footprints.len() - 1
    });
    &mut index.footprints[at]
}

/// Puts one more into the project's library, which is begun if it isn't there.
fn add<T>(libraries: &mut BTreeMap<Arc<str>, Library<T>>, name: &Arc<str>, one: T) {
    let mut all = match libraries.remove(MadeParts::LIBRARY) {
        Some(Library::Read(all)) => all,
        _ => BTreeMap::new(),
    };
    all.insert(name.clone(), one);
    libraries.insert(MadeParts::LIBRARY.into(), Library::Read(all));
}
