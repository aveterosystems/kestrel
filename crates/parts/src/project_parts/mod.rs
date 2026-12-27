//! Parts that were made for a project, such as those the assistant makes from a datasheet. They are kept in memory until
//! the user takes them, and everything that looks into the libraries finds them there. Then they go into a library of
//! the project's own.
//!
//! - this file: what was made
//! - `among`: finding it among what the libraries hold
//! - `files`: writing it into the project's folder, and taking that back

mod among;
mod files;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, path::Path, sync::Arc};

use ecad_kicad::{Error, Tree};
use ecad_model::{LibraryFootprint, SymbolDef};

pub use files::Written;

use crate::{
    FootprintEntry, SymbolEntry,
    index::{footprints::footprint_in, symbols::symbols_in},
};

/// All that was made, each name once for symbols and once for footprints.
#[derive(Clone, Debug, Default)]
pub struct MadeParts(Vec<MadePart>);

/// A symbol or a footprint that was made.
#[derive(Clone, Debug)]
pub struct MadePart {
    pub name: Arc<str>,
    pub body: MadeBody,
    /// Where its figures are from: documents and pages.
    pub source: Arc<str>,
    /// What there is to know of how it was made, one line for each.
    pub notes: Vec<String>,
    /// The 3D model that was made for a footprint, which links it.
    pub model: Option<Arc<MadeModel>>,
    /// It takes the place of the footprint of its name that the project's library has already.
    pub replaces: bool,
}

/// A 3D model that was made.
#[derive(Debug)]
pub struct MadeModel {
    /// As the footprint has it.
    pub path: Arc<str>,
    /// The STEP file.
    pub file: Arc<[u8]>,
    /// Its solids with their sizes and sources, as they were described.
    pub lines: String,
}

#[derive(Clone, Debug)]
pub enum MadeBody {
    /// With its text, under its id in the library.
    Symbol(Arc<SymbolDef>, Arc<SymbolEntry>),
    /// As read for [`plain_layers`](crate::plain_layers).
    Footprint(Arc<LibraryFootprint>, Arc<FootprintEntry>),
}

impl MadePart {
    /// A symbol that was read with its text. `text` is a library with nothing else in it.
    pub fn symbol(mut symbol: SymbolDef, text: &str, source: &str) -> Result<Self, Error> {
        let (mut entries, _) = symbols_in(&Tree::parse(text.into())?, Path::new(MadeParts::LIBRARY))?;
        let mut entry = entries.pop().ok_or(Error::Edit("the symbol is empty"))?;
        // It is in no file.
        entry.spans.clear();
        let name: Arc<str> = (&*entry.name).into();
        symbol.id = MadeParts::id(&name).into();
        Ok(Self {
            name,
            body: MadeBody::Symbol(Arc::new(symbol), Arc::new(entry)),
            source: source.into(),
            notes: vec![],
            model: None,
            replaces: false,
        })
    }

    pub fn footprint(name: &str, read: LibraryFootprint, source: &str) -> Result<Self, Error> {
        let mut entry = footprint_in(&Tree::parse(read.text.as_bytes().to_vec())?, Path::new(name))?;
        entry.name = name.into();
        Ok(Self {
            name: name.into(),
            body: MadeBody::Footprint(Arc::new(read), Arc::new(entry)),
            source: source.into(),
            notes: vec![],
            model: None,
            replaces: false,
        })
    }

    pub fn is_symbol(&self) -> bool {
        matches!(self.body, MadeBody::Symbol(..))
    }

    /// Library and name, as sheets and boards write it.
    pub fn id(&self) -> String {
        MadeParts::id(&self.name)
    }
}

impl MadeParts {
    /// What a project calls the library that they go to.
    pub const LIBRARY: &str = "Project_parts";

    /// Library and name of a part in it.
    pub fn id(name: &str) -> String {
        format!("{}:{name}", Self::LIBRARY)
    }

    /// The path of the 3D model of a footprint in it, as the footprint has it.
    pub fn model_path(name: &str) -> String {
        format!("${{KIPRJMOD}}/{}.3dshapes/{name}.step", Self::LIBRARY)
    }

    /// The 3D models that were made, by the paths that their footprints have.
    pub fn models(&self) -> HashMap<Arc<str>, Arc<[u8]>> {
        let all = self.0.iter().filter_map(|part| part.model.as_ref());
        all.map(|model| (model.path.clone(), model.file.clone())).collect()
    }

    /// With one more, in place of one of its kind with its name.
    pub fn put(&mut self, part: MadePart) {
        self.0
            .retain(|other| other.name != part.name || other.is_symbol() != part.is_symbol());
        self.0.push(part);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn all(&self) -> &[MadePart] {
        &self.0
    }

    /// One by its library and name.
    pub fn find(&self, id: &str, is_symbol: bool) -> Option<&MadePart> {
        let name = id.strip_prefix(Self::LIBRARY)?.strip_prefix(':')?;
        self.0
            .iter()
            .find(|part| &*part.name == name && part.is_symbol() == is_symbol)
    }
}
