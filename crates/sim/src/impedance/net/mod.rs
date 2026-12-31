//! Impedance along the tracks of a net on a real board.
//!
//! Every quarter of a millimetre the board is cut across the track. What copper the cut meets, on
//! the track's own layer and on those above and below, makes a cross-section to solve.
//!
//! - `follower`: follows a net, and keeps what it has solved for the next
//! - `closer`: the whole cross-section at one place
//! - `probe`: only the impedance at one place, for many places of a board
//! - `pieces`: the cuts along a track, and joining their figures to pieces
//! - `apart`: the parts of a pair where a cut does not meet the partner
//! - `cut`: from one cut to a cross-section, and how closely to look
//! - `layers`: what a cut meets above and below its track
//! - `level`: what it meets beside its track
//! - `copper`: the board's copper
//! - `surroundings`: every conductor a cut meets up to the planes, for crosstalk

mod apart;
mod closer;
mod copper;
mod cut;
mod follower;
mod layers;
mod level;
mod pieces;
mod probe;
mod surroundings;

use ecad_model::{LayerId, Nm, Point};

use crate::Problem;
pub use closer::Cross;
pub use copper::is_line;
#[cfg(test)]
pub(super) use cut::Care;
pub use follower::Follower;
pub(crate) use probe::Probe;
pub use surroundings::{Conductors, Surroundings};

/// How the current of a track finds its way back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Return {
    /// Copper above or below covers the whole width of the track.
    Whole,
    /// Copper above or below covers a part of the width.
    Partial,
    /// Only copper beside the track, on its own layer.
    Beside,
    /// None close enough to matter.
    Missing,
    /// The planes are open, but only for one of the net's own holes.
    AtHole,
    /// The track runs inside a copper area of its own net, which is no line at all.
    Inside,
}

/// The frequencies at which the resistance of a track is given: an edge takes it at the frequency it holds most.
pub const RESISTANCE_HERTZ: [f64; 4] = [1e7, 1e8, 1e9, 1e10];

/// A stretch of track whose cross-section stays the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// A place in [`Board::tracks`](ecad_model::Board::tracks).
    pub track: usize,
    pub layer: LayerId,
    pub from: Point,
    pub to: Point,
    pub width: Nm,
    /// Ohms of the track by itself, within about 0.3 % of a far closer look. `None` where no copper
    /// brings the current back.
    pub impedance: Option<f64>,
    /// Seconds per metre of the track by itself, for a fast edge. `None` where the impedance is.
    pub delay: Option<f64>,
    /// Ohms per metre of the track by itself in series, at each of [`RESISTANCE_HERTZ`]. `None` where the impedance is.
    pub resistance: Option<[f64; 4]>,
    /// Ohms between the track and its partner. At a bend the two are taken to be as close as on both sides of it,
    /// and where they are apart it is twice the track's own.
    pub differential: Option<f64>,
    /// The track runs without its partner here.
    pub apart: bool,
    pub path: Return,
    /// The nearest layers above and below that cover the whole width of the track.
    pub planes: [Option<LayerId>; 2],
}

/// The tracks of a net, piece by piece.
#[derive(Clone, Debug)]
pub struct AlongNet {
    pub pieces: Vec<Piece>,
    /// What makes the figures doubtful, such as areas that were never filled.
    pub doubts: Vec<Problem>,
    /// What was taken for granted, in words for the user.
    pub assumptions: Vec<String>,
}
