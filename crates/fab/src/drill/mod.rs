//! Drill files.
//!
//! - `finishing`: what has to be done to holes that no file says.
//! - `holes`: which holes go in which file, and with which bit.
//! - `excellon`: one pass of the drill as an Excellon file.
//! - `map`: one pass as a drawing for people.

mod excellon;
mod finishing;
mod holes;
mod map;

pub(crate) use excellon::document;
pub(crate) use finishing::untold;
pub(crate) use holes::{Hole, MadeFor, Pass, PassKind, passes};
pub(crate) use map::drawing;
