//! How much current copper carries, its resistance and its impedance.

use std::f64::consts::PI;

use ecad_model::{Board, LayerId, Nm, StackKind, Track, Via};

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
    let k = if outer { 0.048 } else { 0.024 };
    warms(k, width as f64 * thick as f64)
}

/// The same for the plating of a via, taken as an outer track with as much copper across it. KiCad's calculator does
/// so too, in `pcb_calculator/calculator_panels/panel_via_size.cpp`. The hole is as wide as the plating leaves it.
pub(crate) fn via_ampacity(via: &Via, plating: f64) -> f64 {
    warms(0.048, PI * (via.drill as f64 + plating) * plating)
}

/// The formula of IPC-2221 for a rise of 10 °C, for copper with this many square nanometres across it.
fn warms(k: f64, across: f64) -> f64 {
    let square_mils = across / 25_400f64.powi(2);
    k * 10f64.powf(0.44) * square_mils.max(0.).powf(0.725)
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
