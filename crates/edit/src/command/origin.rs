//! Where the grid and the files for making the board start.

use ecad_model::{Board, Point};

use super::{Error, check_place};

/// The places of a board that something is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Where the grid starts.
    Grid,
    /// Where drill files, Gerbers and positions of parts are measured from.
    Drill,
}

impl Origin {
    /// Where it is, if that isn't the corner of the page.
    pub fn of(self, board: &Board) -> Option<Point> {
        match self {
            Self::Grid => board.grid_origin,
            Self::Drill => board.drill_origin,
        }
    }

    pub(super) fn set(self, board: &mut Board, at: Option<Point>) -> Result<(), Error> {
        let at = at.filter(|&at| at != Point::ZERO);
        at.map_or(Ok(()), check_place)?;
        match self {
            Self::Grid => board.grid_origin = at,
            Self::Drill => board.drill_origin = at,
        }
        Ok(())
    }

    pub(super) fn step_name(self, is_set: bool) -> &'static str {
        match (self, is_set) {
            (Self::Grid, true) => "Set grid origin",
            (Self::Grid, false) => "Reset grid origin",
            (Self::Drill, true) => "Set drill origin",
            (Self::Drill, false) => "Reset drill origin",
        }
    }
}
