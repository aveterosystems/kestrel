//! Signals: the impedance of a line, or of a pair, along its tracks.
//!
//! - `pairs`: which nets are lines, and what they are called
//! - `speed`: how fast each signal is; `protocols`: what the user set on nets and net classes, and their own protocols
//! - `review`: what every signal on the board loses where it changes layer
//! - `follow`: working out a line away from the interface thread
//! - `judge`: holding the figures against the target, and finding the worst places
//! - `asking`: choosing a line, starting the work and taking in the answers
//! - `typing`: what the user types about a line
//! - `width`: the width, and the gap of a pair, that give an impedance
//! - `squares`: the colours over the tracks
//! - `passing`: the voltage between the planes while the edge goes past a layer change, played over the board
//! - `marks`: what is drawn over those: places without a way back, and where the cut is; `rings`: round the vias where
//!   a signal loses a part of its edge

mod asking;
mod follow;
mod judge;
mod marks;
mod pairs;
mod passing;
mod protocols;
mod review;
mod rings;
mod speed;
mod squares;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_passing;
#[cfg(test)]
mod tests_protocols;
#[cfg(test)]
mod tests_review;
mod typing;
mod width;

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use ecad_model::{Board, Point};
use ecad_sim::Problem;
pub(super) use ecad_sim::signals::Signal;
use ecad_sim::signals::Speed;
use gpui::Task;

pub(super) use follow::{Followed, Look};
pub(super) use judge::{Fault, Judged, Place, is_off, ohms};
pub(super) use pairs::{signal_name, signals};
pub(super) use passing::{SECONDS, Space};
pub(super) use typing::USUAL_TOLERANCE;
pub(super) use width::{Calculator, Question, Worked};
pub(crate) use width::{fitting, limits, planes};

/// What the panel is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Board,
    Line,
}

/// The state of the signals in the Simulate view.
pub(crate) struct Lines {
    pub(super) scope: Scope,
    /// Every line on the board. `None` until the view is opened.
    pub(super) all: Option<Vec<Signal>>,
    pub(super) speeds: HashMap<Signal, Speed>,
    pub(super) review: review::Reviewed,
    pub(super) passing: Option<passing::Passing>,
    pub(super) chosen: Option<Signal>,
    bench: follow::Bench,
    following: Option<Work>,
    /// What is being worked out now.
    pub(super) step: Option<&'static str>,
    pub(super) found: Option<Arc<Followed>>,
    pub(super) judged: Judged,
    pub(super) problems: Vec<Problem>,
    looking: Option<Work>,
    pub(super) look: Option<Look>,
    /// Where the user clicked on the line, to be looked at closely once it has been followed.
    clicked: Option<Point>,
    /// The usual ohms, the target and whether it passes, for each line with a target that was followed.
    pub(super) verdicts: HashMap<Signal, (Option<f64>, f64, bool)>,
    pub(super) calculator: Calculator,
}

impl Lines {
    pub(super) fn new() -> Self {
        Self {
            scope: Scope::Board,
            all: None,
            speeds: HashMap::new(),
            review: review::Reviewed::default(),
            passing: None,
            chosen: None,
            bench: follow::Bench::default(),
            following: None,
            step: None,
            found: None,
            judged: Judged::default(),
            problems: vec![],
            looking: None,
            look: None,
            clicked: None,
            verdicts: HashMap::new(),
            calculator: Calculator::default(),
        }
    }

    /// Drops everything that was worked out, as the board was edited. The chosen line stays if it is still there.
    pub(super) fn are_old(&mut self, board: &Board) {
        let is_there = |s: &Signal| s.nets().all(|n| (n.0 as usize) < board.nets.len());
        *self = Self {
            scope: self.scope,
            chosen: self.chosen.filter(is_there),
            ..Self::new()
        };
    }
}

/// Work on another thread. It stops when this is let go, and its answer is then never heard.
struct Work {
    stop: Arc<AtomicBool>,
    _answer: Task<()>,
}

impl Work {
    fn new(make: impl FnOnce(Arc<AtomicBool>) -> Task<()>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        Self {
            _answer: make(stop.clone()),
            stop,
        }
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
