//! How much current copper carries, its resistance and its impedance.

use ecad_model::{Board, LayerId, Nm, StackKind, Track};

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

/// IPC-2221: the current that warms a track by 10 °C. Outer layers cool better than inner ones.
pub(super) fn ampacity(width: Nm, thick: Nm, outer: bool) -> f64 {
    let mil = |v: Nm| v as f64 / 25_400.;
    let k = if outer { 0.048 } else { 0.024 };
    k * 10f64.powf(0.44) * (mil(width) * mil(thick)).max(0.).powf(0.725)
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
