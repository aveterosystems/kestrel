//! Finds mistakes: design rule checks on boards, electrical rule checks on schematics, and what
//! differs between the two. `footprint` checks a footprint by itself, for the footprint editor, and `symbol` a symbol
//! by itself, for the symbol editor. `ground` says how whole the ground of a board is, and `finish` what makes
//! a layout look unfinished. `accepted` tells which findings
//! on a board the project accepts.

mod accepted;
pub mod drc;
pub mod erc;
pub mod finish;
pub mod footprint;
pub mod ground;
pub mod parity;
pub mod symbol;

pub use accepted::{Mark, TOLD_BY, accepted};
