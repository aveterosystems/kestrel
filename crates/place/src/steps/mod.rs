//! The steps of placing a board, in the order that `place` takes them.
//!
//! - `sides`: the side of the board and the turn that is asked for
//! - `rows`: small parts in front of the pins of their connector
//! - `repeats`: a circuit that is there at each connector of a row, laid out once for all of them
//! - `channels`: circuits that are the same by what joins their parts
//! - `circuits`: each chip laid out with the small parts that are there for it
//! - `alike`: which circuits are the same, and so get one shape
//! - `floor_plan`: where each circuit goes, before any part is placed by itself
//! - `parts`: every part, many times from other settings, and the best kept
//! - `overlaps`: the last overlaps taken out
//! - `room`: whether there is room for all of it

pub(crate) mod alike;
pub(crate) mod channels;
pub(crate) mod circuits;
pub(crate) mod floor_plan;
pub(crate) mod overlaps;
pub(crate) mod parts;
pub(crate) mod repeats;
pub(crate) mod room;
pub(crate) mod rows;
pub(crate) mod sides;
