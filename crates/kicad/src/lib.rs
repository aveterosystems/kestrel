//! KiCad files: read into the model, changed in place and written back without losing anything.
//!
//! A [`Tree`] holds a file exactly as written. [`load_board`] and [`load_schematic`] build the
//! model from trees and hand the trees back, so an edit goes through [`Tree::replace`],
//! [`Tree::insert`] and [`Tree::remove`] with the `src` number of the item, then [`save`].

// A file as text.
mod error;
mod format;
mod layout;
mod save;
mod tree;
mod versions;

// From the text to the model.
mod board;
mod embedded;
mod libraries;
mod notes;
mod project;
mod schematic;
mod settings;
mod values;

pub use board::{LoadedBoard, load_board};
pub use error::Error;
pub use format::{length, number, quote};
pub use libraries::{KicadFolders, load_libraries};
pub use notes::{Note, NoteKind};
pub use save::{Lock, Saved, lock_on, save};
pub use schematic::{LoadedSchematic, LoadedSymbols, SheetFile, load_schematic, load_symbols};
pub use settings::{load_erc_settings, load_settings};
pub use tree::{Children, Node, Repair, RepairKind, Tree};
pub use versions::{
    BOARD_VERSION, RULES_VERSION, SCHEMATIC_VERSION, SYMBOLS_VERSION, TABLE_VERSION, WORKSHEET_VERSION,
};
