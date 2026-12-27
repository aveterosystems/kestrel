//! What changed between an earlier version of a board or a schematic and the one open now: what was added, removed
//! and changed among parts, tracks, vias, areas, drawings and nets.
//!
//! Two items are the same when they have the same uuid, as KiCad 11's compare and merge has it. Nets have no uuid,
//! so they are the same when they have the same name.
//!
//! In reading order:
//! - [`difference`]: one change, with what it is about and where it is
//! - `identity`: the uuid of an item, from its file
//! - `pairs`: matching the items of two versions by it
//! - [`board`]: what changed on a board, and `words` how it is said
//! - [`schematic`]: what changed in a schematic, as its netlist has it
//! - `nets`: which nets came, went or join other pins, on either
//! - `summary`: a list of changes in a few words
//! - [`passage`]: the way from one state to the other a moment at a time, to watch a design being made
//! - [`versions`]: the versions of a project kept in git, saving one and bringing one back

pub mod board;
pub mod difference;
mod identity;
mod nets;
mod pairs;
pub mod passage;
pub mod schematic;
mod summary;
pub mod versions;
mod words;

pub use board::boards;
pub use difference::{Difference, How, Kind, Place};
pub use schematic::schematics;
pub use summary::summary;
