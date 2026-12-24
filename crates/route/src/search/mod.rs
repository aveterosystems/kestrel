//! Finds a way through what is on the board.
//!
//! The way is a chain of plain ways, each with at most one corner, from corner to corner of the things it
//! goes round. Nothing is laid on a grid. Which things matter is only found out when a plain way runs into
//! one: its corners are then places to go to next. Of all ways that are still open, the one that promises the
//! shortest whole is followed first, where every turn counts as some length.
//!
//! - `open`: the ways still to be tried
//! - `find`: follows them
//! - `cost`: what makes one way better than another

mod cost;
mod find;
mod open;

pub(crate) use cost::{Cost, PadEnd, Posture};
pub(crate) use find::{Ask, Found, find, free_part};
