//! KiCad files: read into the model, changed in place and written back without losing anything.
//!
//! A [`Tree`] holds a file exactly as written. [`load_board`] and [`load_schematic`] build the
//! model from trees and hand the trees back, so an edit goes through [`Tree::replace`],
//! [`Tree::insert`] and [`Tree::remove`] with the `src` number of the item, then [`save`].
//! For a board [`write_board`] does that, from the board as it was edited.

mod alternates;
mod board;
mod common;
mod drawn;
mod embedded;
mod format;
mod libraries;
mod notes;
mod project;
mod project_copy;
mod save;
mod schematic;
mod settings;
mod tree;
mod write;

use std::fmt;
use std::path::{Path, PathBuf};

pub use board::{LoadedBoard, load_board, load_board_copy};
pub use format::{length, number, quote};
pub use libraries::{KicadFolders, load_libraries};
pub use notes::{Note, NoteKind};
pub use project_copy::ProjectFiles;
pub use save::{Lock, Saved, lock_on, save};
pub use schematic::{LoadedSchematic, LoadedSymbols, SheetFile, load_schematic, load_symbols};
pub use settings::{load_erc_settings, load_settings};
pub use tree::{Children, Node, Repair, RepairKind, Tree};
pub use write::write_board;

/// The newest formats this crate knows, from KiCad 10.0.
pub const BOARD_VERSION: u32 = 20260206;
pub const SCHEMATIC_VERSION: u32 = 20260306;
pub const SYMBOLS_VERSION: u32 = 20251024;
pub const WORKSHEET_VERSION: u32 = 20231118;
pub const RULES_VERSION: u32 = 20200610;
pub const TABLE_VERSION: u32 = 7;

#[derive(Debug)]
pub enum Error {
    File(PathBuf, std::io::Error),
    /// Too broken to repair.
    Damaged {
        line: usize,
        why: &'static str,
    },
    /// The same, for a named file.
    DamagedFile {
        path: PathBuf,
        line: usize,
        why: &'static str,
    },
    /// Not the kind of file that was asked for.
    WrongKind {
        path: PathBuf,
        wanted: &'static str,
    },
    /// Saving would lose what a newer KiCad put there.
    Newer {
        path: PathBuf,
        version: u32,
    },
    ReadOnly(PathBuf),
    /// A project uses a sheet from outside its folder, so it cannot be copied as a whole.
    Outside(String),
    /// An edit that cannot be made.
    Edit(&'static str),
}

impl Error {
    fn file(path: &Path, e: std::io::Error) -> Self {
        Self::File(path.to_owned(), e)
    }

    /// Names the file a damage was found in.
    fn at(self, path: &Path) -> Self {
        match self {
            Self::Damaged { line, why } => Self::DamagedFile {
                path: path.to_owned(),
                line,
                why,
            },
            other => other,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path, e) => write!(f, "{}: {e}", path.display()),
            Self::Damaged { line, why } => write!(f, "The file is damaged at line {line}: {why}."),
            Self::DamagedFile { path, line, why } => {
                write!(f, "{} is damaged at line {line}: {why}.", path.display())
            }
            Self::WrongKind { path, wanted } => write!(f, "{} is not a KiCad {wanted}.", path.display()),
            Self::Newer { path, version } => write!(
                f,
                "{} is in a newer format ({version}) than this app knows, so it was not saved.",
                path.display()
            ),
            Self::ReadOnly(path) => write!(f, "{} is read-only.", path.display()),
            Self::Outside(sheet) => write!(f, "The sheet {sheet} is outside the project's folder."),
            Self::Edit(why) => write!(f, "The change could not be made: {why}."),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File(_, e) => Some(e),
            _ => None,
        }
    }
}

/// The newest version this crate knows of the kind of file that starts with `head`.
fn known_version(head: &[u8]) -> Option<u32> {
    Some(match head {
        b"kicad_pcb" | b"footprint" | b"module" => BOARD_VERSION,
        b"kicad_sch" => SCHEMATIC_VERSION,
        b"kicad_symbol_lib" => SYMBOLS_VERSION,
        b"kicad_wks" | b"page_layout" | b"drawing_sheet" => WORKSHEET_VERSION,
        b"version" => RULES_VERSION,
        b"sym_lib_table" | b"fp_lib_table" | b"design_block_lib_table" => TABLE_VERSION,
        _ => return None,
    })
}
