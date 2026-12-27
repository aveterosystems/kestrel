//! From an edited schematic back to its files, changing as little of them as possible.
//!
//! As with a board, an item that was edited keeps its text, and only what changed in it is replaced. A copy
//! starts from the text of what it is a copy of. Everything else new is written as KiCad 10 does, in the
//! words that the version of the file has.
//!
//! In reading order: `mod` says which files need writing, `sheet` goes over one of them, and `thing` sorts what
//! is on a sheet by its place in the file. `marks`, `labels`, `drawings`, `cells`, `pictures`, `symbols` and `children` write items
//! of their kind. `fields` holds what symbols, labels and child sheets share, `looks` how texts and lines are
//! drawn, and `words` what depends on the version. `uses` keeps what a sheet says about every place it is used
//! in, `tables` the lists that older top sheets have instead, `library` the drawings of the
//! symbols, `groups` takes things out of the sheet and of their groups, and `old_power` is what older files need
//! for the names of power symbols. `accepted` finds what the things of accepted findings are called. `symbol_file` writes a symbol back into its library, with `symbol_parts` for
//! the new text of its units, pins, drawings and texts.

mod accepted;
mod cells;
mod children;
mod drawings;
mod fields;
mod groups;
mod labels;
mod library;
mod looks;
mod marks;
mod old_power;
mod pictures;
mod sheet;
mod symbol_file;
mod symbol_parts;
mod symbols;
mod tables;
mod thing;
mod uses;
mod words;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ecad_model::{Schematic, Sheet, SymbolDef, Title};

use super::{page, uuid::Uuids};
use crate::{Error, LoadedSchematic, SheetFile, Tree};
pub use accepted::name_sheet_exclusions;
use sheet::SheetWriter;
pub use symbol_file::{new_symbol_library, write_library_symbol};
use words::Words;

const UNSAVED: Error = super::UNSAVED;

/// The text of a symbol for a library in the format of this version, under a name of its own. The symbol has to come
/// with its text, which may be of another version.
pub fn library_symbol_text(symbol: &SymbolDef, name: &str, version: u32) -> Result<String, Error> {
    let written = symbol.written.as_ref().ok_or(UNSAVED)?;
    Words { version }.adapted(written, name)
}

/// The files that differ after the edits that lead from what was loaded to `edited`, each for [`crate::save`].
///
/// It always starts from the files as they were loaded, so it can be called after every edit, and gives the
/// same text for the same schematic. Files that need no change are not among them, and neither are those of
/// sheets that are not used any more. The `src` numbers of `edited` go on belonging to the loaded files.
///
/// A sheet made in the app gets a file of its own. Ask [`new_sheet_path`] first, since the name may be taken.
pub fn write_schematic(loaded: &LoadedSchematic, edited: &Schematic) -> Result<Vec<SheetFile>, Error> {
    let top = loaded.files.first().ok_or(UNSAVED)?;
    let project = top.path.file_stem().unwrap_or_default().to_string_lossy();
    let edited = &*old_power::with_named_pins(loaded, edited)?;
    let mut written = Vec::new();
    for (n, sheet) in edited.sheets.iter().enumerate() {
        if !edited.instances.iter().any(|i| i.sheet == n) {
            continue;
        }
        let file = sheet.origin.and_then(|n| loaded.files.get(n as usize));
        let path = path_of(loaded, sheet)?;
        let (blank_tree, blank_sheet);
        let (tree, old) = match (file, sheet.origin) {
            (Some(file), Some(origin)) => {
                let old = loaded.schematic.sheets.get(origin as usize).ok_or(UNSAVED)?;
                (&file.tree, &**old)
            }
            _ => {
                blank_tree = blank(sheet, top.tree.version())?;
                blank_sheet = Sheet {
                    uuid: sheet.uuid.clone(),
                    // The file has the size of the page already, and nothing else.
                    title: Title {
                        paper: sheet.title.paper.clone(),
                        ..Title::default()
                    },
                    ..Sheet::default()
                };
                (&blank_tree, &blank_sheet)
            }
        };
        let writer = SheetWriter {
            loaded,
            edited,
            number: n,
            tree,
            old,
            new: sheet,
            words: Words::of(tree),
            uuids: Uuids::of(tree),
            project: &project,
        };
        let mut result = writer.write()?;
        if n == 0 {
            tables::change(loaded, edited, &mut result)?;
        }
        if result.is_edited() || file.is_none_or(|file| file.path != path) {
            written.push(SheetFile { path, tree: result });
        }
    }
    Ok(written)
}

/// Where a new sheet with the name `file` goes, which is relative to the project. An error when there is a file
/// already, which it would write over.
pub fn new_sheet_path(loaded: &LoadedSchematic, file: &str) -> Result<PathBuf, Error> {
    let path = beside_top(loaded, file)?;
    if path.exists() {
        return Err(Error::Edit("a file with that name already exists"));
    }
    Ok(path)
}

fn path_of(loaded: &LoadedSchematic, sheet: &Arc<Sheet>) -> Result<PathBuf, Error> {
    let known = sheet.origin.and_then(|n| {
        let (n, n_sheet) = (n as usize, loaded.schematic.sheets.get(n as usize)?);
        (n_sheet.file == sheet.file).then(|| loaded.files[n].path.clone())
    });
    known.map_or_else(|| beside_top(loaded, &sheet.file), Ok)
}

fn beside_top(loaded: &LoadedSchematic, file: &str) -> Result<PathBuf, Error> {
    let top = &loaded.files.first().ok_or(UNSAVED)?.path;
    let name = Path::new(file);
    let is_plain = name.extension().is_some_and(|e| e == "kicad_sch")
        && !file.contains(['$', '\\'])
        && name
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::ParentDir));
    if !is_plain {
        return Err(Error::Edit("the sheet file name must end in .kicad_sch"));
    }
    Ok(top.parent().unwrap_or(Path::new("")).join(name))
}

/// The file of a sheet with nothing on it.
fn blank(sheet: &Sheet, version: u32) -> Result<Tree, Error> {
    let (uuid, paper) = (crate::quote(&sheet.uuid), page::paper(&sheet.title.paper));
    let text = format!(
        "(kicad_sch\n\t(version {version})\n\t(generator \"ecad\")\n\t(uuid {uuid})\n\t{paper}\n\t(lib_symbols)\n)\n"
    );
    Tree::parse(text.into_bytes())
}
