//! What the solvers do with real setups.
//!
//! - `currents` has loads, necks, pins that share and parts in series.
//! - `heat` has a via that must leave a plane alone.
//! - `cables` has wires at connectors.
//! - `readings` has temperatures measured on the board.
//! - `faults` reads what the user is told when a setup or a board cannot be solved.
//! - `asking` asks again, stops half-way and asks from another thread.

mod asking;
mod cables;
mod currents;
mod faults;
mod heat;
mod readings;
#[path = "../small_boards/mod.rs"]
mod small_boards;

use ecad_model::*;
use ecad_sim::*;
use small_boards::*;

/// Ohms from one side of a square of 35 µm copper to the other.
pub(crate) const SQUARE: f64 = 1.7241e-8 / 35e-6;
pub(crate) const B: LayerId = LayerId(1);

/// A supply strip on top and its return below, 40 squares each, from J1 on the left to U1 on the
/// right.
pub(crate) fn pair() -> (Board, Setup) {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(-1.0, -1.0, 42.0, 2.0));
    for (net, layer) in [(A, F), (GND, B)] {
        copper(&mut b, net, layer, vec![slab(0.0, 0.0, 41.0, 1.0)]);
    }
    let ends = |x| {
        vec![
            smd("1", Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, A, F),
            smd("2", Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, GND, B),
        ]
    };
    add(&mut b, part("J1", Point::ZERO, ends(0.25)));
    add(&mut b, part("U1", Point::ZERO, ends(40.75)));
    let mut s = Setup::default();
    s.air.ambient_c = 20.0;
    s.copper.joint = 1e-15;
    s.sources = vec![Supply {
        name: "Input".into(),
        volts: 1.0,
        ohms: 0.01,
        from: pins("J1", "1", "A"),
        to: Some(pins("J1", "2", "GND")),
        ..Default::default()
    }];
    s.loads = vec![Load {
        name: "Chip".into(),
        draws: Demand::Amps(2.0),
        from: pins("U1", "1", "A"),
        to: Some(pins("U1", "2", "GND")),
        ..Default::default()
    }];
    (b, s)
}

pub(crate) fn solve(b: &Board, s: &Setup, study: Study) -> Result<Results, Failure> {
    let aim = Aim {
        error: 0.002,
        ..Default::default()
    };
    Solver::new(b).solve(s, study, &aim, &Control::default(), |_| ())
}

pub(crate) fn close(got: f64, want: f64, share: f64) {
    assert!((got / want - 1.0).abs() < share, "{got} instead of {want}");
}
