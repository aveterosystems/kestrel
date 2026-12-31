//! Checking the board and the schematic in the background, and going through what is wrong with them.
//!
//! The checks themselves are in `ecad-check`. There are two sets: that of the board, which also compares it with its
//! schematic, and that of the schematic.
//!
//! - `run`: starting and stopping the checks, and taking over what they found; `before`: both sets at once, for work
//!   that waits on them
//! - `board`, `schematic`: one set of checks each, away from the interface; `libraries`: what the board is compared with
//! - `finding`: one thing that is wrong, and lists of them; `names`: what the things it is about are called
//! - `choose`: looking at one finding, and going from one to the next; `gap`: where the distance is that is wrong
//! - `accept`: accepting findings, and how bad each kind is
//! - `marks`: the marks in lists and on the drawings
//! - `standing`: how the checks stand, in the tables, the status bar and the properties; `mark`: one thing said of that
//! - `table`: what stands over the rows of the two tables; `properties`: the finding that is looked at

mod accept;
mod before;
mod board;
mod choose;
pub(crate) mod finding;
mod gap;
mod libraries;
pub(crate) mod mark;
pub(crate) mod marks;
mod names;
mod properties;
mod run;
pub(crate) mod schematic;
pub(crate) mod standing;
mod table;
#[cfg(test)]
mod tests;

pub(crate) use before::{Before, Came, Found};
pub(crate) use board::{count_on_board, is_same, is_same_layout};
pub(crate) use choose::CLOSEST;
pub(crate) use ecad_actions::strokes_of;
pub(crate) use finding::{Finding, Findings, Kind, Place};
pub(crate) use gap::{Gap, gap_of_two};
pub(crate) use mark::{CheckMark, MarkShape};
pub(crate) use names::board_item;
pub(crate) use standing::capital;

use std::sync::{Arc, Mutex};

use ecad_check::drc::{Checked, Progress};
use ecad_kicad::FootprintFiles;
use ecad_model::{Board, Exclusion, Schematic};
use ecad_nets::Nets;
use gpui::Task;

use crate::{
    checks::{choose::Chosen, marks::Marked},
    editing::typed::TypedBoxes,
    layout::TableTab,
};

/// Checks that run together and fill one table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Set {
    #[default]
    Board,
    Schematic,
}

impl Set {
    pub(crate) const ALL: [Self; 2] = [Self::Board, Self::Schematic];

    pub(crate) fn of(tab: TableTab) -> Option<Self> {
        match tab {
            TableTab::Drc => Some(Self::Board),
            TableTab::Erc => Some(Self::Schematic),
            _ => None,
        }
    }

    pub(crate) fn tab(self) -> TableTab {
        match self {
            Self::Board => TableTab::Drc,
            Self::Schematic => TableTab::Erc,
        }
    }

    /// What it checks, as it is called within a sentence.
    pub(crate) fn subject(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Schematic => "schematic",
        }
    }
}

/// The checks of the design that is open.
#[derive(Default)]
pub(crate) struct Checks {
    sets: [Checking; 2],
    /// The board as it was last checked. Kept whole, so that after an edit only what is near it is checked again.
    checked: Option<Arc<Checked>>,
    /// The footprints of libraries that were read, so that only those that change are read again.
    footprint_files: Arc<Mutex<FootprintFiles>>,
    /// The board the findings are of. After an edit their numbers may stand for other things.
    board: Option<Board>,
    /// The same for the schematic.
    schematic: Option<Arc<Schematic>>,
    /// The nets of the schematic that board was compared with. They follow a change of the sheets.
    compared: Option<Arc<Nets>>,
    chosen: Option<Chosen>,
    marked: Marked,
    /// All that was not checked is listed over a table, and not only the first.
    all_missed: bool,
    /// The box for why a finding is accepted. The keyboard goes there as soon as it is on show, if it is wanted.
    pub reason: TypedBoxes<(), (Set, Exclusion)>,
    wants_reason: bool,
    /// The set whose severities are on show in the board setup.
    pub severities_of: Set,
}

/// How one set of checks stands.
#[derive(Default)]
pub(crate) struct Checking {
    pub state: State,
    /// What the last run that came to its end has found.
    pub findings: Option<Arc<Findings>>,
    /// What that run could not check, and why, in sentences.
    pub missed: Vec<String>,
    /// How many runs have come to their end.
    pub run: u32,
}

#[derive(Default)]
pub(crate) enum State {
    #[default]
    Never,
    Running(Running),
    Done,
    Stopped,
    /// They came to no end, and why.
    Failed(String),
}

/// Checks on their way. They stop when this goes.
pub(crate) struct Running {
    progress: Arc<Progress>,
    /// How far they are, in per cent, as it was last shown.
    pub percent: u32,
    _tasks: [Task<()>; 2],
}

impl Drop for Running {
    fn drop(&mut self) {
        self.progress.stop();
    }
}

impl Checks {
    /// The footprints of libraries that were read, to read no file twice.
    pub(crate) fn footprint_files(&self) -> Arc<Mutex<FootprintFiles>> {
        self.footprint_files.clone()
    }

    pub(crate) fn of(&self, set: Set) -> &Checking {
        &self.sets[set as usize]
    }

    fn of_mut(&mut self, set: Set) -> &mut Checking {
        &mut self.sets[set as usize]
    }
}

impl Checking {
    pub(crate) fn is_running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }
}
