//! The geometry of tracks before they are tracks: directions, corners and paths.
//!
//! - `heading`: which way a leg goes, and how sharply two legs meet
//! - `corners`: the kinds of corners a route can have, and the plain ways between two places
//! - `hull`: the places to turn at when going round something
//! - `path`: places joined by straight legs
//! - `offset`: a path moved sideways

mod corners;
mod heading;
mod hull;
mod offset;
mod path;

pub use corners::Corners;
pub(crate) use corners::Way;
pub(crate) use heading::{Heading, square_to, unit};
pub(crate) use hull::{Round, around, convex, nearest_on_ring};
pub(crate) use offset::offset;
pub(crate) use path::{Path, on_leg};
