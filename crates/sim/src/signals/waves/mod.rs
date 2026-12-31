//! An edge that runs along lines, and what comes back from every place where they change.
//!
//! The copper of a signal is a [`Network`]: lines without loss that meet at places. Each line is cut into cells that a
//! wave crosses in the same time. At every step each cell hands over the wave that has reached its end, and what goes on
//! from there and what goes back follows from Kirchhoff's laws alone (Branin, Proc. IEEE 55, 1967; the same with
//! resistors and capacitors at the ends: Dommel, IEEE Trans. PAS-88, 1969). docs/SIGNALS.md has the equations and checks.
//!
//! - `cells`: lines cut into cells of equal delay
//! - `steps`: from one moment to the next
//! - `reading`: the figures at one pin, as the voltage goes by
//! - `run`: the whole time until it is quiet, and the pictures kept of it

mod cells;
mod reading;
mod run;
mod steps;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ibis;
#[cfg(test)]
mod tests_kibis;

pub use reading::Reading;
pub(super) use run::FINE;
#[cfg(test)]
pub(super) use run::run_with;
pub use run::{Run, run};

use super::Edge;
use crate::ibis::Die;

/// A length of line with one impedance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Seconds from one end to the other.
    pub delay: f64,
    pub ohms: f64,
    /// In series from one end to the other.
    pub resistance: f64,
}

/// A line between two places, as its parts from the first to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub ends: [usize; 2],
    pub parts: Vec<Part>,
}

/// What hangs on a place, to ground.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub place: usize,
    pub ohms: Option<f64>,
    pub farads: f64,
}

/// What pulls the signal up from nought to one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driver {
    pub place: usize,
    /// Everything in series with it, more than nothing.
    pub ohms: f64,
    pub edge: Edge,
}

/// Lines that meet at places, all of which can be reached from the driver.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    /// How many places there are.
    pub places: usize,
    pub lines: Vec<Line>,
    pub driver: Driver,
    pub loads: Vec<Load>,
    /// Buffers of IBIS models, at some places. One at the driver's place drives instead of it, and switches at nought
    /// seconds.
    pub dies: Vec<(usize, Die)>,
}

impl Network {
    /// Where every place comes to rest, as a share of the driver's own step. Lines without loss drop nothing.
    pub fn level(&self) -> f64 {
        let taken: f64 = self.loads.iter().filter_map(|l| l.ohms).map(|ohms| 1.0 / ohms).sum();
        1.0 / (1.0 + self.driver.ohms * taken)
    }

    /// The voltage everything rests at before the edge and after it. Lines take as nothing at rest, which leaves
    /// out what a load drops across their resistance.
    pub fn levels(&self) -> [f64; 2] {
        if self.dies.is_empty() {
            return [0.0, self.level()];
        }
        let is_driven = self.dies.iter().any(|(place, _)| *place == self.driver.place);
        let taken: f64 = self.loads.iter().filter_map(|l| l.ohms).map(|ohms| 1.0 / ohms).sum();
        [false, true].map(|after| {
            let source = if is_driven {
                0.0
            } else {
                f64::from(u8::from(after)) / self.driver.ohms
            };
            let drives = if is_driven { 0.0 } else { 1.0 / self.driver.ohms };
            let into_place = |volts: f64| {
                let buffers = self.dies.iter().map(|(_, die)| die.at_rest(volts, after));
                let (amps, slope) = buffers.fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
                (amps + source - (taken + drives) * volts, slope - taken - drives)
            };
            crate::ibis::solve(into_place, 0.0)
        })
    }
}
