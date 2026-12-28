//! Making symbols, footprints and 3D models that no library has, from what their datasheets say. They are in no file until
//! whoever has the draft takes it over.
//!
//! - this file: the part that was made, and whether its name is free
//! - `footprint`: one from the sizes of a package or its land pattern
//! - `symbol`: one from a list of pins, or as a changed copy of another
//! - `model`: the 3D model of a footprint
//! - `checks`: what has to be right before it is taken

mod checks;
mod footprint;
pub(crate) mod model;
mod symbol;

use ecad_parts::{MadePart, MadeParts};

use crate::{Done, Kind, given::Given};

pub(crate) use footprint::KIND as FOOTPRINT;
pub(crate) use model::KIND as MODEL;
pub(crate) use symbol::KIND as SYMBOL;

/// A part that was made and found right.
#[derive(Clone, Debug)]
pub struct NewPart {
    part: MadePart,
    said: String,
    left: Vec<String>,
}

impl NewPart {
    pub(crate) fn kind(&self) -> &'static Kind {
        match self.part.is_symbol() {
            true => &SYMBOL,
            false => &FOOTPRINT,
        }
    }

    pub(crate) fn done(&self) -> Done {
        Done {
            made: vec![self.part.clone()],
            said: self.said.clone(),
            left: self.left.clone(),
            ..Done::default()
        }
    }
}

/// Where the figures are from, which has to be said, as nobody could check them otherwise.
fn source<'a>(given: &'a Given) -> Result<&'a str, String> {
    let source = given.given["source"].as_str().map(str::trim).unwrap_or_default();
    match source.is_empty() {
        true => Err("source has to say which document and page the figures are from.".into()),
        false => Ok(source),
    }
}

/// Refuses a name that a file has, and one that was made for this draft and is in use by now, as what uses it would
/// keep the old one.
fn check_name(given: &Given, name: &str, is_symbol: bool) -> Result<(), String> {
    let id = MadeParts::id(name);
    let index = &given.libraries.search().index;
    let is_there = match is_symbol {
        true => index.find_symbol(&id).is_some(),
        false => index.find_footprint(&id).is_some(),
    };
    if !is_there {
        return Ok(());
    }
    if given.libraries.made().find(&id, is_symbol).is_none() {
        return Err(format!("The project has a {id} already. Give another name."));
    }
    let is_used = match is_symbol {
        true => {
            let mut sheets = given.schematic.sheets.iter();
            sheets.any(|sheet| sheet.library.iter().any(|symbol| *symbol.id == *id))
        }
        false => given.board.footprints.iter().any(|part| *part.library == *id),
    };
    match is_used {
        true => Err(format!(
            "{id} is in use already. Take that back with undo_action, or give another name."
        )),
        false => Ok(()),
    }
}
