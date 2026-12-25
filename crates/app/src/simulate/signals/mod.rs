//! Signals: the impedance of a line, or of a pair, along its tracks.
//!
//! - `pairs`: which nets are lines, and which two make a differential pair
//! - `follow`: working out a line away from the interface thread
//! - `judge`: holding the figures against the target, and finding the worst places
//! - `asking`: choosing a line, starting the work and taking in the answers
//! - `width`: the width, and the gap of a pair, that give an impedance
//! - `squares`: the colours over the tracks
//! - `marks`: what is drawn over those: places without a way back, and where the cut is

mod asking;
mod follow;
mod judge;
mod marks;
mod pairs;
mod squares;
#[cfg(test)]
mod tests;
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
use gpui::Task;

pub(super) use asking::USUAL_TOLERANCE;
pub(super) use follow::{Followed, Look};
pub(super) use judge::{Fault, Judged, Place, is_off, ohms};
pub(super) use pairs::{Signal, signal_name, signal_of, signals};
pub(super) use width::{Calculator, Question, Worked};
pub(crate) use width::{fitting, limits, planes};

/// The state of the signals in the Simulate view.
pub(crate) struct Lines {
    /// Every line on the board. `None` until the view is opened.
    pub(super) all: Option<Vec<Signal>>,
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
            all: None,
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
