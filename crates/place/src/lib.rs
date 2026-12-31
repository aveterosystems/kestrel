//! Places the parts of a board by itself, by what the circuit needs.
//!
//! [`place`] takes a [`Request`] and gives a few layouts that differ, the best first, each with its [`Measures`] and the
//! one command that puts it on the board. [`measure`] says the same of the board as it is.
//!
//! In reading order:
//! - `request`: what is asked, how the work is followed and stopped, and why there may be no answer
//! - `wish`: what the circuit needs, as plain data
//! - `place`: the steps one after the other
//! - `steps`: each of them
//! - `scene`: the board as bodies, wires, wants and the ground they stand on
//! - `search`: how places are looked for
//! - `measure` and `layout`: what comes out
//!
//! [`place_names`] stands by itself: it finds places for the names of parts and for captions on the silkscreen, in
//! `silkscreen`.

mod layout;
mod measure;
mod place;
mod request;
mod scene;
mod search;
mod silkscreen;
mod steps;
mod wish;

pub use layout::Layout;
pub use measure::{Measures, Met, clashes, measure};
pub use place::place;
pub use request::{Error, Progress, Request, Which};
pub use scene::{is_connector, is_hole};
pub use silkscreen::{Caption, Captions, Names, Says, place_names};
pub use wish::{AT_EDGE, Need, PadRef, Row, Run, Thing, Wish};
