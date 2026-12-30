//! Places the parts of a board by itself, by what the circuit needs.
//!
//! [`place`] takes a [`Request`] and gives a few layouts that differ, the best first, each with its [`Measures`] and the
//! one command that puts it on the board. [`measure`] says the same of the board as it is.
//!
//! In reading order:
//! - `request`: what is asked, how the work is followed and stopped, and why there may be no answer
//! - `wish`: what the circuit needs, as plain data
//! - `scene`: the board as bodies, wires, wants and the ground they stand on
//! - `global`: a first idea of where everything goes, all parts at once
//! - `anneal`: makes it better on the exact measures, one part or two at a time
//! - `settle`: takes the last overlaps out
//! - `tries`: does this many times with other settings and keeps the best
//! - `prepare`: turns parts over, and lays out channels that are alike, before all of that
//! - `fronts`: stands small parts at the pins of their connector, also before that
//! - `measure` and `layout`: what comes out
//!
//! [`place_names`] stands by itself: it finds places for the names of parts and for captions on the silkscreen, in
//! `silkscreen`.

mod anneal;
mod dice;
mod fronts;
mod global;
mod layout;
mod measure;
mod modules;
mod place;
mod plan;
mod prepare;
mod request;
mod room;
mod scene;
mod settle;
mod silkscreen;
mod tries;
mod wish;

pub use layout::Layout;
pub use measure::{Measures, Met, clashes, measure};
pub use place::place;
pub use request::{Error, Progress, Request, Which};
pub use scene::is_connector;
pub use silkscreen::{Caption, Captions, Names, Says, place_names};
pub use wish::{AT_EDGE, Need, PadRef, Run, Thing, Wish};
