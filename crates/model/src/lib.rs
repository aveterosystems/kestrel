//! The design as every other crate sees it: lengths, shapes, boards and sheets.
//!
//! Nothing here knows about files, windows or solvers. A [`Board`] or [`Schematic`] clones in
//! constant time, so background work takes a clone and the editor carries on.
//!
//! `geometry` holds points, boxes and arcs, `grid` what things are placed on. `board` and `schematic` hold the two halves of a design,
//! `symbol_place` how a symbol lies on its sheet, `picture` a picture on one, `table` a table on one, `pin_functions` what its pins do, `settings` and `erc_settings` what a project asks of
//! each, `libraries` what a schematic can take its parts from, `variant` the ways one design is built, and `wire_hops` how wires cross.

mod board;
mod erc_settings;
mod geometry;
mod grid;
mod libraries;
mod picture;
mod pin_functions;
mod schematic;
mod settings;
mod symbol_place;
mod table;
mod variant;
mod wire_hops;

pub use board::*;
pub use erc_settings::*;
pub use geometry::*;
pub use grid::*;
pub use libraries::*;
pub use picture::*;
pub use schematic::*;
pub use settings::*;
pub use symbol_place::*;
pub use table::*;
pub use variant::*;
pub use wire_hops::*;

/// Where an item came from in its file, so a save can change that place and leave the rest alone.
/// `None` or a number from [`MADE`] up for things made in the app. The rest means something only to the
/// file crate.
pub type Source = Option<u32>;
