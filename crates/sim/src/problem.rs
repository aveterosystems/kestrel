//! What stands in the way of an answer.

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
