//! What a layer change costs an edge, with how far that figure may be from the truth.

use super::edge::Edge;
use super::planes::{Lines, Planes, Scattering, Store};

/// How far a figure may be off, as a share of it. Real vias with tracks and pads were solved in 3D, and
/// docs/RETURN_PATHS.md lists each one: single vias came within a tenth, and pairs read up to a fifth
/// low.
const SINGLE_OFF: f64 = 0.1;
const PAIR_LOW: f64 = 0.25;
/// Near the end of the planes, where they came within a fifth.
const END_OFF: f64 = 0.2;
/// What tracks and pads lose by themselves, which is not worked out here. It shows where a via loses next
/// to nothing.
const TRACKS: f64 = 0.0025;

/// Shares of the energy in the slope of an edge that have not come out when the edge is over. The truth
/// lies between the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    pub least: f64,
    pub most: f64,
}

impl Lost {
    /// Between two figures, as they were worked out.
    pub(super) fn between(a: f64, b: f64, pair: bool, near_end: bool) -> Self {
        let off = if near_end { END_OFF } else { SINGLE_OFF };
        let low = if pair { off.max(PAIR_LOW) } else { off };
        Self {
            least: (a.min(b) * (1.0 - off)).max(0.0),
            most: (a.max(b) * (1.0 + low) + TRACKS).min(1.0),
        }
    }
}

/// The figure for one stack of planes, and nothing where there is none to cross. `None` where it is
/// beyond what can be worked out.
pub fn lost(planes: Option<&Planes>, lines: &Lines, edge: Edge, store: &Store) -> Option<f64> {
    let Some(planes) = planes else { return Some(0.0) };
    let waves = |hertz| Some(Scattering::new(planes, hertz, lines, store)?.waves);
    let into: f64 = lines.drive.iter().map(|d| d * d).sum();
    Some(1.0 - edge.passed(waves)? / into)
}
