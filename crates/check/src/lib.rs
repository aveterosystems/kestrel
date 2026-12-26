//! Finds mistakes: design rule checks on boards, electrical rule checks on schematics, and what
//! differs between the two. `footprint` checks a footprint by itself, for the footprint editor, and `symbol` a symbol
//! by itself, for the symbol editor.

pub mod drc;
pub mod erc;
pub mod footprint;
pub mod parity;
pub mod symbol;
