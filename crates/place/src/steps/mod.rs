//! The steps of placing a board, in the order that `place` takes them.
//!
//! - `sides`: the side of the board and the turn that is asked for
//! - `floor_plan`: where each circuit goes, before any part is placed by itself
//! - `parts`: every part, many times from other settings, and the best kept
//! - `overlaps`: the last overlaps taken out
//! - `room`: whether there is room for all of it

pub(crate) mod floor_plan;
pub(crate) mod overlaps;
pub(crate) mod parts;
pub(crate) mod room;
pub(crate) mod sides;
