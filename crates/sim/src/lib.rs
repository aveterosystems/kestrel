//! Power and heat on the real copper of a board.

mod air;
mod background;
mod control;
mod copper;
mod heat;
pub mod impedance;
mod map;
mod notes;
mod outline;
mod places;
mod power;
mod session;
mod setup;
mod solve;
mod stack;
mod targets;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod testing;
mod tree;

// The shared test boards name this crate from outside.
#[cfg(test)]
extern crate self as ecad_sim;

pub use background::{Background, News};
pub use control::Control;
pub use heat::{Heat, HotPlace, PartResult};
pub use map::{Map, MapSquare};
pub use power::{HoleResult, LayerLoss, LoadResult, Place, Power, SourceResult, Spot};
pub use session::{Aim, Resistance, Results, Solver, Study};
pub use setup::*;
pub use stack::odd_hole;
pub use targets::{Signals, Target};

use ecad_model::Point;

/// Something the user has to put right first, in plain words that say how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub text: String,
    /// Where on the board, if it is somewhere.
    pub at: Option<Point>,
}

impl Problem {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            at: None,
        }
    }
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Told to stop.
    Stopped,
    /// Everything found wrong at once, so the user need not run again to find the next.
    Problems(Vec<Problem>),
    /// The equations did not settle. No number is given, because it could be wrong.
    NotSolved,
}
