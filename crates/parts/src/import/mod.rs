//! Parts out of the zips that part sites and suppliers give, such as SnapEDA, Ultra Librarian, SamacSys and LCSC.
//!
//! Every site has its own folders, so the files are told apart by what they are and not by where they lie. Nothing is
//! written until the part goes to the user's own library, and then under names made here.
//!
//! - this file: what a zip holds, and a part put together from it
//! - [`zip`]: reading files out of a zip, which is not to be trusted
//! - [`contents`]: which of the files are symbols, footprints and 3D models, and which belong together
//! - [`footprint`]: the text of a footprint with its 3D model where it was found, turned if need be

mod contents;
mod footprint;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod written;
mod zip;

use std::path::Path;
use std::sync::Arc;

use ecad_model::{Footprint, SymbolDef};

use crate::OwnLibrary;
pub(crate) use footprint::with_files;

/// What a zip holds that can be used.
#[derive(Debug)]
pub struct Supplied {
    /// With their texts. At least one.
    pub symbols: Vec<SymbolDef>,
    pub footprints: Vec<SuppliedFootprint>,
    pub models: Vec<SuppliedModel>,
}

/// The file of a footprint.
#[derive(Debug)]
pub struct SuppliedFootprint {
    pub name: String,
    text: Vec<u8>,
    version: u32,
}

/// The file of a 3D model.
#[derive(Clone, Debug)]
pub struct SuppliedModel {
    /// What it is called in the user's own library.
    pub name: String,
    pub data: Arc<[u8]>,
}

/// A part out of a zip as it would be in the user's own library.
#[derive(Clone, Debug)]
pub struct NewPart {
    /// Under the name that it gets, with its text.
    pub symbol: SymbolDef,
    pub footprint: Option<NewFootprint>,
}

#[derive(Clone, Debug)]
pub struct NewFootprint {
    pub name: String,
    pub footprint: Arc<Footprint>,
    /// Its models are called [`INSIDE`] and their name in it.
    pub(crate) text: String,
    /// The models from the zip that it uses.
    pub models: Vec<SuppliedModel>,
}

/// How the path of a model starts that is not a file yet, as for one inside a board file.
pub const INSIDE: &str = "kicad-embed://";

impl Supplied {
    /// Reads a zip. What is wrong with it is said in words for the user.
    pub fn read(path: &Path) -> Result<Self, String> {
        contents::sorted(zip::Archive::open(path)?)
    }

    /// The place of the footprint that a symbol asks for, or else the first one.
    pub fn footprint_for(&self, symbol: usize) -> Option<usize> {
        contents::footprint_for(self, symbol)
    }

    /// Puts together a symbol and a footprint, by their places, with the 3D model turned by so many quarters.
    pub fn part(&self, symbol: usize, footprint: Option<usize>, turn: u8) -> Result<NewPart, String> {
        let symbol = self.symbols.get(symbol).ok_or("That symbol no longer exists.")?;
        let footprint = footprint.and_then(|n| self.footprints.get(n));
        let footprint = footprint.map(|footprint| footprint::made(footprint, &self.models, turn));
        let name = symbol.id.split_once(':').map_or(&*symbol.id, |(_, name)| name);
        Ok(NewPart {
            symbol: SymbolDef {
                id: format!("{}:{}", OwnLibrary::NAME, plain(name)).into(),
                ..symbol.clone()
            },
            footprint: footprint.transpose()?,
        })
    }
}

/// All files in a zip, each with its name, which has `/` between its folders and leads to nowhere outside of them.
pub fn unzip(bytes: Vec<u8>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut zip = zip::Archive::new(bytes)?;
    let names: Vec<_> = zip.entries.iter().map(|entry| entry.name.clone()).collect();
    let files = names.into_iter().enumerate();
    files.map(|(n, name)| Ok((name, zip.read(n)?))).collect()
}

/// A name that can be that of a file on every system and of a part in KiCad, whatever a zip says.
fn plain(name: &str) -> String {
    let is_odd = |c: char| c.is_control() || "%$<>\"\\/:*?|{}".contains(c);
    let name: String = name
        .trim()
        .chars()
        .map(|c| if is_odd(c) { '_' } else { c })
        .take(120)
        .collect();
    // A dot in front hides a file, and Windows drops one at the end.
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        "Part".into()
    } else {
        name.to_owned()
    }
}
