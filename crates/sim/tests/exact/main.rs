//! Checks against answers that are known on paper. The formulas and their sources are in
//! docs/SIMULATION.md. Run with `--nocapture` to see the table.
//!
//! - `resistance` measures copper of simple shapes, and a via.
//! - `plates` and `strips` warm up copper by a part on it, and `strips` also by its own current.
//! - `still_air` warms boards that lie or stand in still air.
//! - `vias` takes heat through a board, and `bodies` across the gap under a part.
//! - `sinks` lets it out through heatsinks.
//! - `cables` lets heat out, or in, by a wire at the end of a strip.

mod bodies;
mod cables;
mod plates;
mod resistance;
mod sinks;
#[path = "../small_boards/mod.rs"]
mod small_boards;
mod still_air;
mod strips;
mod vias;

use std::f64::consts::PI;

use ecad_model::*;
use ecad_sim::*;
use small_boards::*;

/// Resistance of copper, Ωm.
pub(crate) const RHO: f64 = 1.7241e-8;
/// Copper carries this much heat in the solver, W/mK.
pub(crate) const K: f64 = 390.0;

/// Ohms from one side of a square of 35 µm copper to the other.
pub(crate) const SQUARE: f64 = RHO / 35e-6;

pub(crate) fn setup() -> Setup {
    let mut s = Setup::default();
    s.air.ambient_c = 20.0;
    // A perfect joint, as the formulas assume.
    s.copper.joint = 1e-15;
    s.laminate = Laminate {
        through: 0.29,
        along: 0.81,
    };
    s
}

pub(crate) fn say(name: &str, got: f64, exact: f64, estimate: f64) -> f64 {
    let error = got / exact - 1.0;
    println!(
        "{name:40} {got:10.5} {exact:10.5} {:+8.3} % (estimated {:.3} %)",
        error * 100.0,
        estimate * 100.0
    );
    error.abs()
}

/// The same film on both faces and no radiation, so that the formulas hold.
pub(crate) fn cooled(h: f64) -> Setup {
    let mut s = setup();
    s.air.film = Some([h, h]);
    s.air.emissivity = 0.0;
    s
}

pub(crate) fn heated(mut s: Setup, watts: f64) -> Setup {
    s.parts.push(PartHeat {
        part: "X".into(),
        watts,
        ..Default::default()
    });
    s
}

pub(crate) fn heat(b: &Board, s: &Setup) -> Heat {
    let aim = Aim {
        error: 0.002,
        ..Default::default()
    };
    let r = Solver::new(b)
        .solve(s, Study::Heat, &aim, &Control::default(), |_| ())
        .unwrap();
    let h = (**r.heat.as_ref().unwrap()).clone();
    assert!(h.imbalance < 1e-5, "{}", h.imbalance);
    h
}

/// Rise above 20 °C on the top layer.
pub(crate) fn rise(h: &Heat, x: f64, y: f64) -> f64 {
    h.at(F, Point::mm(x, y)).unwrap() - 20.0
}

/// Modified Bessel functions K0, K1 and I1 by their integrals (Abramowitz and Stegun 9.6.24, 9.6.19).
pub(crate) fn bessel(x: f64) -> (f64, f64, f64) {
    let sum = |end: f64, f: &dyn Fn(f64) -> f64| {
        let n = 20_000;
        let d = end / n as f64;
        (0..n).map(|i| f((i as f64 + 0.5) * d)).sum::<f64>() * d
    };
    let k0 = sum(20.0, &|t| (-x * t.cosh()).exp());
    let k1 = sum(20.0, &|t| (-x * t.cosh()).exp() * t.cosh());
    let i1 = sum(PI, &|t| (x * t.cos()).exp() * t.cos()) / PI;
    (k0, k1, i1)
}
