//! Design rule checks on a board.
//!
//! [`Checked::new`] checks a whole board on all cores and can be watched and stopped through a
//! [`Progress`]. After an edit, [`Checked::update`] checks again only what is near it.
//!
//! [`find`] looks for one kind alone, for whoever is to mend it.
//!
//! - `kind`: every kind of finding, with its usual severity
//! - `topics`: those that are about the same, for lists
//! - `left_out`: what a project asks for and nothing here looks for yet, so that silence is not an answer
//! - `finding`: one thing that is wrong
//! - `polygon`: outlines as polygons, for what is only seen on all the copper of a net together
//! - `scene`: the board as the checks see it
//! - `checks`: the checks themselves, one idea in each file; `creepage` and `library`: those that need several
//! - `signals`: return paths and crosstalk, which KiCad does not check
//! - `severities`: how bad each kind is in this project
//! - `stale`: what has to be checked again after a change
//! - `run`: runs the checks on all cores
//! - `silkscreen`: what a text would run into where it is not yet, for whoever looks for a place for it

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
mod signals;
mod silkscreen;
mod stale;
mod topics;

pub use finding::{Finding, Limit};
pub use kind::Kind;
pub use left_out::{empty_areas, left_out};
pub use run::{Checked, Progress, find};
pub use signals::RETURN_LOOK;
pub use silkscreen::Silkscreen;
pub use topics::TOPICS;

use scene::Scene;
