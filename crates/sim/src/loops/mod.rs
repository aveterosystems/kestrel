//! The loop in which a converter switches its current, and the inductance it has on the real copper.
//!
//! While a converter switches, the current of its input leaps from one switch to the other within nanoseconds. The
//! path it takes for that, from the input capacitors through the switches and back, stores energy in its field that
//! rings and radiates. That is its inductance, and the layout decides it.
//!
//! A [`Loop`] names the parts that current passes, and [`inductance`] says what their copper makes of it. In reading
//! order:
//!
//! - `laying`: the copper around a loop, taken from a board, with a flat plate for each part of the loop
//! - `sheets`: that copper on a grid of squares
//! - `network`: the pieces that carry current between them, with the barrels of vias
//! - `kernel`: what one piece does to another; `induction`: what all of them do to each other
//! - `spreading`: how the current then spreads
//! - `currents`: that current as pieces a field can be added up from; `moment`: how strongly it radiates, and which way
//! - `answer`: the loop on finer grids until its figure holds still
//!
//! docs/SWITCHING_LOOPS.md says how far the answers can be trusted.

mod answer;
mod currents;
mod induction;
mod kernel;
mod laying;
mod moment;
mod network;
mod sheets;
mod spreading;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_area;
#[cfg(test)]
mod tests_boards;
#[cfg(test)]
mod tests_field;

use ecad_model::{LayerId, NetId};

pub(crate) use answer::NOT_JOINED;
pub use answer::inductance;
pub use currents::{Currents, Level, Upright};
pub use laying::hull;
pub(crate) use moment::length;

/// A part that the current of a loop goes through: a capacitor or a switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passed {
    /// Its place in [`ecad_model::Board::footprints`].
    pub part: usize,
    /// The pads it enters by and those it leaves by, as places in [`ecad_model::Footprint::pads`]. All pads of a side
    /// are on one net.
    pub enters: Vec<usize>,
    pub leaves: Vec<usize>,
}

/// The parts that a converter switches its current through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loop {
    /// One after the other, in the order of the current. The switches of a chip are one part.
    pub switches: Vec<Passed>,
    /// Side by side: each closes the loop by itself.
    pub capacitors: Vec<Passed>,
}

/// What the layout makes of a loop.
#[derive(Clone, Debug)]
pub struct LoopResult {
    /// With all capacitors at once, each part as a flat plate over its pads.
    pub henries: f64,
    /// In the order of [`Loop::capacitors`].
    pub capacitors: Vec<CapacitorResult>,
    /// How far the copper's figures may be off, as a share: what a grid half as fine changes, and no less than the
    /// checks against known answers leave open.
    pub error: f64,
    /// The area the loop radiates with, in square metres: the magnetic moment of its current for one ampere, with what
    /// the copper beneath carries back. For a flat ring of track in the air it is the area inside it.
    pub area: f64,
    /// How far that may be off, as a share, found as for `error`.
    pub area_error: f64,
    /// The side of a square of the grid, in millimetres.
    pub square_mm: f64,
    /// Where the current runs, for one ampere in the loop.
    pub maps: Vec<LoopMap>,
    /// The same with its direction and with what runs up and down, for the field it makes: on the grid, and on one of
    /// squares twice as large, to tell how far that field may be off.
    pub currents: [Currents; 2],
    /// From the top copper to the bottom copper, in metres.
    pub thickness: f64,
    /// How far round the pads of the loop copper was looked at, in metres.
    pub around: f64,
}

/// What one capacitor does in a loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapacitorResult {
    /// The share of the loop's current that comes from it.
    pub share: f64,
    /// Henries of the loop if it were the only one. `None` when its copper does not reach the switches.
    pub alone: Option<f64>,
}

/// The current on one layer of copper.
#[derive(Clone, Debug)]
pub struct LoopMap {
    pub layer: LayerId,
    /// Of a square, in nanometres.
    pub side: f64,
    pub squares: Vec<LoopSquare>,
}

/// The current in one square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopSquare {
    pub net: NetId,
    /// Top left corner in nanometres.
    pub min: [f64; 2],
    /// Amperes per millimetre of width, for one ampere in the loop.
    pub density: f64,
}
