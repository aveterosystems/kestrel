//! The design as every other crate sees it: lengths, shapes, boards and sheets.
//!
//! Nothing here knows about files, windows or solvers. A [`Board`] or [`Schematic`] clones in
//! constant time, so background work takes a clone and the editor carries on.

mod board;
mod geom;
mod schematic;

pub use board::*;
pub use geom::*;
pub use schematic::*;

/// Where an item came from in its file, so a save can change that place and leave the rest alone.
/// `None` or a number from [`MADE`] up for things made in the app. The rest means something only to the
/// file crate.
pub type Source = Option<u32>;
