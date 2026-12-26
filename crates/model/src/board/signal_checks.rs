//! Checks of return paths and crosstalk, which KiCad does not have, so its files have no place for them.

use std::sync::Arc;

use crate::Nm;

/// Which nets are checked for their return path and crosstalk, and the limits. All off unless switched on.
#[derive(Clone, Debug, PartialEq)]
pub struct SignalChecks {
    /// Tracks over a gap in the plane that brings their current back.
    pub gaps: bool,
    /// Vias between two planes with no way for the return current to follow.
    pub changes: bool,
    pub crosstalk: bool,
    /// The net classes whose nets are checked, by name.
    pub classes: Vec<Arc<str>>,
    /// How far from a signal via a via or capacitor may be that carries its return current between the planes.
    pub return_distance: Nm,
    /// The most crosstalk allowed, as a share of the step on the other net.
    pub crosstalk_limit: f64,
    /// Of the fastest edge on the checked nets, in seconds.
    pub rise_time: f64,
}

impl Default for SignalChecks {
    fn default() -> Self {
        Self {
            gaps: false,
            changes: false,
            crosstalk: false,
            classes: Vec::new(),
            // 200 mil: Texas Instruments, High-Speed Interface Layout Guidelines, SPRAAR7J, section 2.4.
            return_distance: 5_080_000,
            // Intel, AN 672: Transceiver Link Design Guidelines, "Crosstalk control".
            crosstalk_limit: 0.01,
            // The fastest edge of PCI Express at 2.5 GT/s, as the impedance figures take it.
            rise_time: 50e-12,
        }
    }
}

impl SignalChecks {
    /// Whether any check is on for any net.
    pub fn is_on(&self) -> bool {
        (self.gaps || self.changes || self.crosstalk) && !self.classes.is_empty()
    }
}
