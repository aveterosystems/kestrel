//! What copper may carry before it gets warm.
//!
//! The formula is that of IPC-2221B, 6.2: `I = k · ΔT^0.44 · A^0.725`, with the cross-section `A` in square mils and `k`
//! 0.048 on the outside of a board and 0.024 inside. A via is taken as a track on the outside with as much copper across
//! it as the plating of its hole has, as KiCad's calculator does (`pcb_calculator/calculator_panels/panel_via_size.cpp`).

use std::f64::consts::PI;

use ecad_model::Nm;

/// How much warmer than the board the copper may get, in kelvin.
pub const RISE: f64 = 10.0;
/// The average in holes that IPC-6012 asks for in boards of class 2.
pub const PLATING: Nm = 20_000;
const MIL: f64 = 25_400.0;

/// What a track may carry, in amps.
pub fn of_track(width: Nm, thickness: Nm, is_outside: bool) -> f64 {
    let k = if is_outside { 0.048 } else { 0.024 };
    warms(k, width as f64 * thickness as f64)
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
        near(of_via(mm(0.4), PLATING), 1.95);
    }
}
