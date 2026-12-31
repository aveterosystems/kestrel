//! The impedance, delay, coupling and loss of tracks, from their cross-section.
//!
//! - `stackup`: the board's sheets as the solver needs them
//! - `laminate`: a laminate's dielectric constant and loss at any frequency
//! - `section`: which copper a cross-section holds, and the usual lines
//! - `place`: that copper put in its place between the sheets
//! - `shape`: a cross-section as straight edges
//! - `panels`: those edges cut into short panels
//! - `field`: the charge on every panel
//! - `floating`: copper of no net, whose charge is nought
//! - `dense`: the small full matrices behind it
//! - `modes`: from matrices to impedance, delay and coupling
//! - `loss`: a line at one frequency, with its losses
//! - `coupled`: a step on one line of a stretch, and what every line shows at both ends
//! - `rough`: what rough copper adds to the resistance and inductance of its skin
//! - `answer`: solving a cross-section
//! - `trust`: what an answer assumes and how far it holds
//! - `search`: the width or gap that gives an impedance, and impedance against width
//! - `spread`: the range of those figures over boards as made, from the tolerances of their inputs
//! - `net`: impedance along the tracks of a net on a real board
//! - `edge`: what the edge of a signal meets along them

mod answer;
mod coupled;
pub(crate) mod dense;
mod edge;
mod field;
mod floating;
mod laminate;
mod loss;
mod modes;
mod net;
mod panels;
mod place;
mod rough;
mod search;
mod section;
mod shape;
mod spread;
mod stackup;
#[cfg(test)]
mod tests;
mod trust;

pub use answer::{Answer, solve, solve_on_grid};
pub use coupled::{Noise, step_noise};
pub use edge::{Stretch, met_by_edge};
pub use loss::Wave;
pub use modes::{Crosstalk, Mode, Pair};
pub(crate) use net::Probe;
pub use net::{AlongNet, Conductors, Cross, Follower, Piece, RESISTANCE_HERTZ, Return, Surroundings, is_line};
pub use search::{Found, Limits, find_gap, find_width, find_width_and_gap, impedance_by_width};
pub use section::{Arrangement, Line, Section, Strip};
pub use spread::{Input, Made, Range, Tolerances, Verdict, spread};
pub use stackup::Stackup;
pub use trust::Trust;

/// Metres per second.
pub(crate) const LIGHT: f64 = 299_792_458.0;
/// Farads per metre.
pub(crate) const ELECTRIC: f64 = 8.854_187_812_8e-12;
/// Henries per metre.
pub(crate) const MAGNETIC: f64 = 1.256_637_062_12e-6;
/// Of copper at 20 °C, in ohm metres.
const RESISTIVITY: f64 = 1.7241e-8;
