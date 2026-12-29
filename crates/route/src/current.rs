//! What copper may carry before it gets warm.
//!
//! The formula is that of IPC-2221B, 6.2: `I = k · ΔT^0.44 · A^0.725`, with the cross-section `A` in square mils and `k`
//! 0.048 on the outside of a board and 0.024 inside. A via is taken as a track on the outside with as much copper across
//! it as the plating of its hole has, as KiCad's calculator does (`pcb_calculator/calculator_panels/panel_via_size.cpp`).

use std::f64::consts::PI;

use ecad_model::{Board, LayerId, Nm, StackKind, StackLayer};

/// How much warmer than the board the copper may get, in kelvin.
pub const RISE: f64 = 10.0;
/// The average in holes that IPC-6012 asks for in boards of class 2.
pub const PLATING: Nm = 20_000;
const MIL: f64 = 25_400.0;
/// The usual copper, for a board that doesn't say.
pub(crate) const USUAL_COPPER: Nm = 35_000;

/// How thick the copper of a layer is.
pub(crate) fn copper_of(board: &Board, layer: LayerId) -> Nm {
    let is_it = |sheet: &&StackLayer| sheet.kind == StackKind::Copper(layer);
    let known = board.stackup.iter().find(is_it).map(|sheet| sheet.thickness);
    known.filter(|&thickness| thickness > 0).unwrap_or(USUAL_COPPER)
}

/// What a track may carry, in amps.
pub fn of_track(width: Nm, thickness: Nm, is_outside: bool) -> f64 {
    let k = if is_outside { 0.048 } else { 0.024 };
    warms(k, width as f64 * thickness as f64)
}

/// How wide a track has to be to carry so many amps.
pub fn width_for(amps: f64, thickness: Nm, is_outside: bool) -> Nm {
    let k = if is_outside { 0.048 } else { 0.024 };
    let across = (amps.max(0.0) / (k * RISE.powf(0.44))).powf(1.0 / 0.725) * MIL.powi(2);
    (across / thickness.max(1) as f64).ceil() as Nm
}

/// What a via with such a hole may carry, in amps. The hole is as wide as the plating leaves it.
pub fn of_via(hole: Nm, plating: Nm) -> f64 {
    warms(0.048, PI * (hole + plating) as f64 * plating as f64)
}

/// For copper with this many square nanometres across it.
fn warms(k: f64, across: f64) -> f64 {
    k * RISE.powf(0.44) * (across / MIL.powi(2)).max(0.0).powf(0.725)
}

#[cfg(test)]
mod tests {
    use ecad_model::mm;

    use super::*;

    /// 54.25 square mils are 2.39 A outside and half of that inside, and the 40.9 of a hole of 0.4 mm are 1.95 A.
    #[test]
    fn it_is_what_the_formula_gives_by_hand() {
        let near = |amps: f64, wanted: f64| assert!((amps - wanted).abs() < 0.01, "{amps}");
        near(of_track(mm(1.0), 35_000, true), 2.39);
        near(of_track(mm(1.0), 35_000, false), 1.195);
        assert!((width_for(2.39, 35_000, true) - mm(1.0)).abs() < 5_000);
        near(of_via(mm(0.4), PLATING), 1.95);
    }
}
