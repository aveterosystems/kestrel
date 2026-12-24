//! Design rule checks on a board.
//!
//! [`Checked::new`] checks a whole board on all cores and can be watched and stopped through a
//! [`Progress`]. After an edit, [`Checked::update`] checks again only what is near it.
//!
//! - `kind`: every kind of finding, with its usual severity
//! - `left_out`: what a project asks for and nothing here looks for yet
//! - `finding`: one thing that is wrong
//! - `polygon`: outlines as polygons, for what is only seen on all the copper of a net together
//! - `scene`: the board as the checks see it
//! - `checks`: the checks themselves, one idea in each file; `creepage` and `library`: those that need several
//! - `severities`: how bad each kind is in this project, and which findings it accepts
//! - `change`: what is different between two boards
//! - `stale`: what has to be checked again after a change
//! - `run`: runs the checks on all cores

mod change;
mod checks;
mod creepage;
mod finding;
mod kind;
mod left_out;
mod library;
mod polygon;
mod run;
mod scene;
mod severities;
mod stale;

pub use finding::{Finding, Limit};
pub use kind::Kind;
pub use left_out::left_out;
pub use run::{Checked, Progress};

use scene::Scene;
