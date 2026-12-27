//! Wires that stay in order whatever is done around them.
//!
//! `index` finds the wires and contacts at a place while they change, `meeting` tells whether a dot belongs
//! where things meet, `tidy` puts and removes dots and joins pieces of wire, and `trim` takes out what a new
//! part shorts. `drag` keeps wires attached to what moves, with `stretch` for the wires and `route` for the
//! way each of them takes, or `maze` where no simple way is free. `corner` moves a corner by itself. `elbow` is
//! the corner of a wire that is being drawn, and `gap` takes a stretch out of a wire.

mod corner;
mod drag;
mod elbow;
mod gap;
mod index;
mod maze;
mod meeting;
mod route;
mod stretch;
mod tidy;
mod trim;

pub(super) use corner::drag_corner;
pub use drag::Corners;
pub(super) use drag::{drag, plain_wire};
pub use elbow::elbow;
pub use gap::stretch_around;
pub(super) use gap::take_stretch_out;
pub(super) use tidy::{break_at, clean, remove_dots, tidy, tidy_all};
pub(super) use trim::trim;
