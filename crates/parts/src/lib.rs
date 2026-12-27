//! The parts that a project can use: all symbols and footprints of its libraries, found while typing.
//!
//! Knows nothing of the window. In reading order:
//!
//! - [`index`]: what the libraries hold, read once and kept in a file from one start to the next
//! - [`kinds`]: sorting parts into a few kinds, such as sensors and connectors
//! - [`families`]: what sort of part one is by its reference, and which go first in a list
//! - [`plain_names`]: what one part and its footprint are called in plain words
//! - [`search`]: the parts that some words find, best first
//! - [`libraries`]: all of them, for work away from the window
//! - [`fit`]: the footprints that a symbol can have
//! - [`symbol`]: reading one symbol out of a large library
//! - [`checks`]: whether symbol, footprint and 3D model belong together
//! - [`bench`]: a part by itself on a sheet and a small board of its own, to look at
//! - [`layers`]: the layers that a footprint is looked at on
//! - [`own`]: the library for the user's own parts, and KiCad's list of libraries
//! - [`project_library`]: adding a symbol library to a project's own list
//! - [`project_parts`]: parts made for a project, before and after they are in a library of its own
//! - [`import`]: parts out of the zips of part sites

mod bench;
mod checks;
mod families;
mod fit;
mod import;
mod index;
mod kinds;
mod layers;
mod libraries;
mod own;
mod plain_names;
mod project_library;
mod project_parts;
mod search;
mod symbol;

pub use bench::{BOARD_MARGIN, Bench, Joined, body_size};
pub use checks::{Check, Legs, Triangle, Weight, check_model, check_pins, legs, turned, without_pin};
pub use families::Family;
pub use fit::footprints_for;
pub use import::{INSIDE, NewFootprint, NewPart, Supplied, SuppliedFootprint, SuppliedModel, unzip};
pub use index::{FootprintEntry, FootprintLibrary, Index, SymbolEntry, SymbolLibrary, SymbolPlace, read_index};
pub use kinds::{Kind, kind_of};
pub use layers::{OUTLINE, TOP_COPPER, plain_layers};
pub use libraries::Libraries;
pub use own::{Listing, NotAdded, OwnLibrary};
pub use plain_names::{package, what_it_is};
pub use project_library::list_in_project;
pub use project_parts::{MadeBody, MadeModel, MadePart, MadeParts, Written};
pub use search::{Found, Search};
pub use symbol::read_symbol;
