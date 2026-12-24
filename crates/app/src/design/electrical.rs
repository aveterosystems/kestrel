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

    /// The width that gives a surface track this impedance over the next copper layer, or `None`
    /// on inner layers and where the file does not say enough.
    pub(crate) fn width_for(&self, ohms: f64, l: LayerId) -> Option<Nm> {
        if !self.outer(l) || self.facts.copper.len() < 2 {
            return None;
        }
        let stack = &self.board.stackup;
        let at = stack.iter().position(|s| s.kind == StackKind::Copper(l))?;
        let is_copper = |k: StackKind| matches!(k, StackKind::Copper(_));
        let walk: Vec<usize> = if self.facts.copper.first() == Some(&l) {
            (at + 1..stack.len()).collect()
        } else {
            (0..at).rev().collect()
        };
        let between: Vec<_> = walk
            .into_iter()
            .map(|i| &stack[i])
            .take_while(|s| !is_copper(s.kind))
            .collect();
        let height: Nm = between.iter().map(|s| s.thickness).sum();
        let er = between.iter().find_map(|s| s.permittivity)?;
        let z = |w: f64| microstrip(w, height as f64, self.foil(l) as f64, er);
        let (mut lo, mut hi) = (30_000f64, 3_000_000f64);
        if height == 0 || z(lo) <= ohms {
            return None;
        }
        for _ in 0..40 {
            let m = (lo + hi) / 2.;
            if z(m) > ohms { lo = m } else { hi = m }
        }
        Some(lo as Nm)
    }
}

/// IPC-2141 for a track on the surface.
pub(super) fn microstrip(w: f64, h: f64, t: f64, er: f64) -> f64 {
    87. / (er + 1.41).sqrt() * (5.98 * h / (0.8 * w + t)).ln()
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
