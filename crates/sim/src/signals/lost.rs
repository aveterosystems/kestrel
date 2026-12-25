//! What a layer change costs an edge, with how far that figure may be from the truth.

use super::edge::Edge;
use super::planes::{Lines, Planes, Scattering, Store};

/// How far a figure may be above the truth and below it, as a share of it. Real vias with tracks and pads
/// were solved in 3D, and docs/RETURN_PATHS.md lists each one: none read more than a tenth high, and
/// pairs and thin tracks up to a fifth low.
const HIGH: f64 = 0.1;
const LOW: f64 = 0.25;
/// What tracks and pads lose by themselves, which is not worked out here, and is most for the quickest
/// edges. It shows where a via loses next to nothing.
const TRACKS: f64 = 0.005;

/// Following an edge in steps of time and frequency is this fine.
const ROUNDING: f64 = 1e-3;

/// Shares of the energy in the slope of an edge that have not come out when the edge is over. The truth
/// lies between the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    pub least: f64,
    pub most: f64,
}

impl Lost {
    /// Between two figures, as they were worked out.
    pub(super) fn between(a: f64, b: f64) -> Self {
        Self {
            least: (a.min(b) * (1.0 - HIGH)).max(0.0),
            most: (a.max(b) * (1.0 + LOW) + TRACKS).min(1.0),
        }
    }

    /// Whether it may be more than the tracks by themselves leave in doubt. Below that it says nothing of the via.
    pub fn stands_out(self) -> bool {
        self.most >= 2.0 * TRACKS
    }
}

/// The figure for one stack of planes, and nothing where there is none to cross. `None` where it is
/// beyond what can be worked out, or cannot be true as more comes out than went in.
pub fn lost(planes: Option<&Planes>, lines: &Lines, edge: Edge, store: &Store) -> Option<f64> {
    let Some(planes) = planes else { return Some(0.0) };
    let waves = |hertz| Some(Scattering::new(planes, hertz, lines, store)?.waves);
    let into: f64 = lines.drive.iter().map(|d| d * d).sum();
    let lost = 1.0 - edge.passed(waves)? / into;
    (lost > -ROUNDING).then_some(lost)
}
