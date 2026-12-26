//! Impedance at single places of a board, for whoever asks about many of them.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use ecad_model::{Board, NetId, Point, Track};

use super::copper::BoardCopper;
use super::cut::{Cut, USUAL};
use super::follower::solved;
use super::pieces::Solved;
use crate::impedance::section::Section;
use crate::impedance::stackup::Stackup;

/// Reads the board once, and keeps what it has solved.
pub(crate) struct Probe {
    stack: Stackup,
    copper: BoardCopper,
    solved: Mutex<HashMap<Section, Solved>>,
}

impl Probe {
    pub fn new(board: &Board, stack: Stackup) -> Self {
        Self {
            stack,
            copper: BoardCopper::new(board),
            solved: Mutex::default(),
        }
    }

    /// The board's sheets, as it was given them.
    pub fn stack(&self) -> &Stackup {
        &self.stack
    }

    /// Ohms of a track at a place, which goes the way of `along` there. Of one that runs beside its
    /// partner it is half of what the two have against each other. `None` where no copper brings the
    /// current back.
    pub fn ohms(&self, track: &Track, at: Point, along: Point, partner: Option<NetId>) -> Option<f64> {
        if along == Point::ZERO {
            return None;
        }
        let meeting = Cut::new(&USUAL, track, at, along).meeting(&self.stack, &self.copper, partner);
        let section = meeting.section?;
        let all = || self.solved.lock().unwrap_or_else(PoisonError::into_inner);
        let known = all().get(&section).copied();
        let found = known.unwrap_or_else(|| {
            let found = solved(&self.stack, &section, USUAL.fineness);
            all().insert(section, found);
            found
        });
        let [own, pair] = found.ohms;
        // The second track is the partner only where that runs beside the first.
        pair.filter(|_| meeting.has_partner).map(|p| p / 2.0).or(own)
    }
}
