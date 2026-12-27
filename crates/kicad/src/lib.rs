//! KiCad files: read into the model, changed in place and written back without losing anything.
//!
//! A [`Tree`] holds a file exactly as written. [`load_board`] and [`load_schematic`] build the
//! model from trees and hand the trees back, so an edit goes through [`Tree::replace`],
//! [`Tree::insert`] and [`Tree::remove`] with the `src` number of the item, then [`save`].
//! [`write_board`] and [`write_schematic`] do that, from a board or schematic as it was edited, and
//! [`write_footprint`] for the file of one footprint. [`relayer`] is for
//! more or fewer copper layers, which nearly everything in the file has a say in.

// A file as text.
mod colours;
mod error;
mod format;
mod json_text;
mod layout;
mod save;
mod tree;
mod versions;

// From the text to the model.
mod board;
mod embedded;
mod footprint_files;
mod installed;
mod jobset;
mod libraries;
mod notes;
mod project;
mod project_copy;
mod schematic;
mod settings;
mod values;
mod variants;

// From an edited board or schematic back to the text.
mod write;

pub use board::{LoadedBoard, load_board, load_board_copy};
pub use error::Error;
pub use footprint_files::{FootprintFiles, load_footprint, parse_footprint};
pub use format::{length, number, quote};
pub use jobset::{Destination, JOBSET_ENDING, Job, Jobset};
pub use libraries::{KicadFolders, LibraryKind, ListedLibrary, listed_libraries, load_libraries, load_symbol};
pub use notes::{Note, NoteKind};
pub use project::{net_settings_text, read_net_settings, write_net_settings, write_project_text};
pub use project_copy::ProjectFiles;
pub use save::{Lock, Saved, lock_on, save};
pub use schematic::{
    LoadedSchematic, LoadedSymbols, SheetFile, load_schematic, load_schematic_copy, load_sheet, load_symbols,
    parse_symbols,
};
pub use settings::{ChecksOf, check_settings_text, load_erc_settings, load_settings};
pub use tree::{Children, Node, Repair, RepairKind, Tree};
pub use variants::write_project_variants;
pub use versions::{
    BOARD_VERSION, RULES_VERSION, SCHEMATIC_VERSION, SYMBOLS_VERSION, TABLE_VERSION, WORKSHEET_VERSION,
};
pub use write::{
    library_symbol_text, name_exclusions, name_sheet_exclusions, new_footprint, new_project, new_sheet_path,
    new_symbol_library, relayer, write_board, write_footprint, write_library_symbol, write_schematic,
};
