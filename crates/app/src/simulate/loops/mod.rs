//! Switching loops: the inductance of the loops that converters switch their current in, and where that current runs.
//!
//! - `asking`: working them out away from the interface thread, and choosing one
//! - `picture`: the colours over the copper, what the pointer finds there, and the rings round the parts
//!
//! Which loops there are comes from the layout needs, so one that is missing or wrong is put right there. Their
//! sections in the panel are in `simulate::panel::loops`.

mod asking;
mod picture;

pub(crate) use picture::{FAINT, densest_of};

use std::sync::Arc;

use ecad_actions::needs::needs_of;
use ecad_model::{Board, Schematic};
use ecad_needs::switching_loops;
use ecad_sim::{
    Copper, Problem,
    loops::{Loop, LoopResult, Passed},
};

use crate::simulate::signals::Work;

/// The state of the switching loops in the Simulate view.
#[derive(Default)]
pub(crate) struct Loops {
    /// `None` until they were looked for.
    pub(super) found: Option<Vec<Found>>,
    pub(super) chosen: usize,
    /// What is being worked out now.
    pub(super) step: Option<&'static str>,
    of: Option<Of>,
    /// Goes on until this is let go.
    _work: Option<Work>,
}

/// One loop of the board.
pub(super) struct Found {
    pub asked: Loop,
    pub name: String,
    /// `None` until it is worked out.
    pub answer: Option<Result<Answer, Vec<Problem>>>,
}

pub(super) struct Answer {
    pub result: Arc<LoopResult>,
    pub seconds: f64,
}

/// What the loops were worked out for.
struct Of {
    revision: u64,
    schematic: Arc<Schematic>,
    copper: Copper,
}

impl Loops {
    /// Drops everything that was worked out, as the board was edited.
    pub(super) fn are_old(&mut self) {
        *self = Self {
            chosen: self.chosen,
            ..Self::default()
        };
    }

    pub(super) fn chosen(&self) -> Option<&Found> {
        self.found.as_ref()?.get(self.chosen)
    }

    /// What is in the way of the loop on show.
    pub(super) fn problems(&self) -> &[Problem] {
        match self.chosen().and_then(|found| found.answer.as_ref()) {
            Some(Err(problems)) => problems,
            _ => &[],
        }
    }
}

impl Found {
    pub(super) fn result(&self) -> Option<&Arc<LoopResult>> {
        Some(&self.answer.as_ref()?.as_ref().ok()?.result)
    }
}

/// The switching loops of a board. It takes a while on a large design.
pub(crate) fn loops_of(board: &Board, schematic: &Schematic) -> Vec<Loop> {
    switching_loops(board, &needs_of(board, schematic))
}

/// The parts that switch the current, such as "Q1 and Q2".
pub(crate) fn loop_name(board: &Board, asked: &Loop) -> String {
    let names: Vec<&str> = asked.switches.iter().map(|s| part_name(board, s)).collect();
    names.join(" and ")
}

pub(crate) fn part_name<'a>(board: &'a Board, passed: &Passed) -> &'a str {
    board.footprints.get(passed.part).map_or("", |f| f.reference())
}

/// Such as "1.30 nH".
pub(crate) fn nanohenries(henries: f64) -> String {
    format!("{:.2}\u{a0}nH", henries * 1e9)
}
