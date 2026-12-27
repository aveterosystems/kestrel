//! How much current copper carries, its resistance and its impedance.

use ecad_model::{Board, LayerId, Nm, StackKind, Track, Via};
use ecad_route::current;

use crate::design::Design;

/// Copper resistivity at 20 °C, in ohm metres.
const COPPER: f64 = 1.72e-8;

/// One ounce, for boards whose file gives no copper thickness.
const OUNCE: Nm = 35_000;

impl Design {
    /// Thickness of a copper layer.
    pub(crate) fn foil(&self, layer: LayerId) -> Nm {
        foil(&self.board, layer)
    }

    pub(crate) fn amps(&self, track: &Track) -> f64 {
        ampacity(track.width, self.foil(track.layer), self.outer(track.layer))
    }

    pub(crate) fn outer(&self, l: LayerId) -> bool {
        self.facts.copper.first() == Some(&l) || self.facts.copper.last() == Some(&l)
    }
}

/// The current that warms a track by 10 °C. Outer layers cool better than inner ones.
pub(super) fn ampacity(width: Nm, thick: Nm, outer: bool) -> f64 {
    current::of_track(width, thick, outer)
}

/// The same for the plating of a via.
pub(crate) fn via_ampacity(via: &Via, plating: f64) -> f64 {
    current::of_via(via.drill, plating.round() as Nm)
}

pub(crate) fn ohms(length: f64, width: Nm, thick: Nm) -> f64 {
    let area = width as f64 * thick as f64 * 1e-18;
    if area > 0. {
        COPPER * length * 1e-9 / area
    } else {
        f64::INFINITY
    }
}

pub(crate) fn foil(board: &Board, layer: LayerId) -> Nm {
    let found = board
        .stackup
        .iter()
        .find(|s| s.kind == StackKind::Copper(layer))
        .map(|s| s.thickness);
    found.filter(|t| *t > 0).unwrap_or(OUNCE)
}
