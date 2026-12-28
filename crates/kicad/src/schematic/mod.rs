//! From `.kicad_sch` and `.kicad_sym` trees to the model.
//!
//! What each word means, and what is assumed when one is missing, is ported from KiCad's
//! `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp`. This holds for every file here.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.
//!
//! The schematic as a whole:
//! - [`sheet_files`]: finds and reads the file of every sheet
//! - [`sheet_uses`]: every place a sheet is used, since one file may be used many times
//! - [`references`]: what each symbol is called in each of those places
//! - [`more_sheets`]: files that a project takes in later
//!
//! What one file holds:
//! - [`reader`]: what the files below share
//! - [`sheet`]: a sheet, which sends each item to the file that reads it
//! - [`wires`], [`labels`], [`symbols`], [`child_sheets`], [`shapes`], [`texts`], [`text_boxes`],
//!   [`tables`], [`pictures`] and [`properties`]: the items
//! - [`library`] and [`pins`]: the drawings of symbols, in a sheet or in a library of their own
//! - [`library_text`]: the text of such a symbol, for a sheet that takes it in
//! - [`alternates`]: the functions chosen for pins that have several

mod alternates;
mod child_sheets;
mod labels;
mod library;
mod library_text;
mod more_sheets;
mod pictures;
mod pins;
mod properties;
mod reader;
mod references;
mod shapes;
mod sheet;
mod sheet_files;
mod sheet_uses;
mod symbols;
mod tables;
mod text_boxes;
mod texts;
mod wires;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_model::Schematic;

use self::sheet_files::SheetFiles;
use crate::notes::Note;
use crate::project::Project;
use crate::{Error, Tree};

pub use library::{LoadedSymbols, load_symbols, parse_symbols};
pub use more_sheets::load_sheet;
pub(crate) use pictures::LAST_AT_300;
pub(crate) use reader::{STANDARD_PROPERTIES, with_slashes, words_of};
pub(crate) use references::{PINS_NAME_POWER_BEFORE, naming_pin};
pub(crate) use text_boxes::are_usual_margins;

pub struct SheetFile {
    pub path: PathBuf,
    /// The `src` numbers in the sheet at the same place in [`Schematic::sheets`] are node numbers in it.
    pub tree: Tree,
}

pub struct LoadedSchematic {
    pub schematic: Schematic,
    /// One for each of [`Schematic::sheets`], in the same order.
    pub files: Vec<SheetFile>,
    /// What the files hold that the model does not, or not exactly.
    pub notes: Vec<Note>,
    /// The design variants the project file lists.
    pub variants: Vec<ecad_model::Variant>,
}

/// Reads a sheet and every sheet below it, with bus aliases from the project file next to it.
pub fn load_schematic(path: &Path) -> Result<LoadedSchematic, Error> {
    load_schematic_copy(path, &[])
}

/// The same with some of the files read from copies of them. Each of `copies` names a file and where its copy is.
pub fn load_schematic_copy(path: &Path, copies: &[(PathBuf, PathBuf)]) -> Result<LoadedSchematic, Error> {
    let project = Project::read(&path.with_extension("kicad_pro"));
    let mut loaded = with_sheets_below(path, project.as_ref().ok().and_then(Option::as_ref), copies)?;
    loaded.schematic.check_settings = Arc::new(loaded.check_settings_in(&path.with_extension("kicad_pro")));
    if project.is_err() {
        loaded.notes.insert(0, Note::of_project());
    }
    Ok(loaded)
}

fn with_sheets_below(
    path: &Path,
    project: Option<&Project>,
    copies: &[(PathBuf, PathBuf)],
) -> Result<LoadedSchematic, Error> {
    let SheetFiles {
        files,
        mut parts,
        mut notes,
    } = sheet_files::read_all(path, copies)?;
    let instances = sheet_uses::find(&parts, path, &mut notes);
    let old = references::Old::of(&mut parts[0], files[0].tree.version());
    let mut variables = Arc::default();
    if let Some(project) = project {
        variables = Arc::new(project.variables.clone());
        let aliases = Arc::make_mut(&mut parts[0].sheet.bus_aliases);
        aliases.extend(project.bus_aliases.iter().cloned());
    }
    let sheets = parts.into_iter().enumerate().map(|(n, part)| {
        let uses: Vec<_> = instances.iter().filter(|i| i.sheet == n).map(|i| &i.path).collect();
        Arc::new(references::settle(part.sheet, &uses, &old))
    });
    let schematic = Schematic {
        sheets: Arc::new(sheets.collect()),
        instances: Arc::new(instances),
        variables,
        check_settings: Arc::default(),
        wire_hops: project.map(|p| p.wire_hops).unwrap_or_default(),
    };
    Ok(LoadedSchematic {
        schematic,
        files,
        notes,
        variants: project.map(|p| p.variants.clone()).unwrap_or_default(),
    })
}
