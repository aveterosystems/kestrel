//! Checks that a board can be tested by probes, which KiCad does not have, so its files have no place for them.

use crate::Nm;

/// What the checks of test points ask for. All off unless switched on.
#[derive(Clone, Debug, PartialEq)]
pub struct TestPointChecks {
    /// Every net that joins two pads or more has a test point.
    pub every_net: bool,
    /// Test points are at least `spacing` apart, middle to middle.
    pub apart: bool,
    /// Test points are at least `part_distance` from the pads of other parts.
    pub clear_of_parts: bool,
    pub spacing: Nm,
    pub part_distance: Nm,
}

impl Default for TestPointChecks {
    fn default() -> Self {
        Self {
            every_net: false,
            apart: false,
            clear_of_parts: false,
            // 100 mil, the pitch of the usual bed-of-nails probe.
            spacing: 2_540_000,
            // 50 mil, so that a probe that lands off centre still misses the next pad.
            part_distance: 1_270_000,
        }
    }
}
