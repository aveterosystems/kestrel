//! From ways on the grid to tracks on the board.
//!
//! - `exact`: tracks and vias, measured by the rules
//! - `showing`: the tracks so far, for whoever watches

pub(in crate::many) mod exact;
pub(in crate::many) mod showing;
