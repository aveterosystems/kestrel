//! Makes a way that was found into one that a designer would lay.
//!
//! - `tighten`: leaves out corners that are not needed
//! - `spread`: moves legs off what they pass where there is room to spare
//! - `soften`: cuts square corners
//! - `round`: turns corners into arcs

mod round;
mod soften;
mod spread;
mod tighten;

pub(crate) use round::{LONGEST, SHARP, TRIES, rounded, tangent, turn_at};
pub(crate) use spread::shifted;
pub(crate) use tighten::price;

use ecad_model::Nm;

use crate::room::Room;
use crate::search::Cost;
use crate::shape::{Corners, Heading, Path};

/// `spare` is how much further than asked legs go from other things when they can.
pub(crate) fn tidy(room: &mut Room, path: Path, before: Option<Heading>, cost: &Cost, spare: Nm) -> Path {
    let path = tighten::tighten(room, path.without_loops(), before, cost);
    if cost.corners == Corners::Free {
        return path;
    }
    let path = match cost.corners {
        Corners::Ninety => path,
        _ => soften::soften(room, path),
    };
    spread::spread(room, path, spare)
}
