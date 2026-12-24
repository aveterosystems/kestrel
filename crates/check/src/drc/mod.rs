//! Design rule checks on a board.
//!
//! [`Checked::new`] checks a whole board on all cores and can be watched and stopped through a
//! [`Progress`]. After an edit, [`Checked::after`] checks again only what is near it.
//!
//! - `kind`: every kind of finding, with its usual severity
//! - `finding`: one thing that is wrong
//! - `polygon`: outlines as polygons, for what is only seen on all the copper of a net together
//! - `scene`: the board as the checks see it
//! - `checks`: the checks themselves, one idea in each file
//! - `run`: runs them on all cores

mod checks;
mod finding;
mod kind;
mod polygon;
mod run;
mod scene;

pub use finding::{Finding, Limit};
pub use kind::Kind;
pub use run::{Checked, Progress};

use scene::Scene;
