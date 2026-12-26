//! What comes out: a place for each part that moved, and how good it is.

use ecad_edit::{Command, PartPlace};

use crate::measure::Measures;

/// One way to lay out the parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub places: Vec<PartPlace>,
    pub measures: Measures,
}

impl Layout {
    /// Puts the parts there, as one step to undo.
    pub fn command(&self) -> Command {
        Command::Place(self.places.clone())
    }
}
