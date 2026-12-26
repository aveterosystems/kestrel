//! Boards whose temperature others have measured. Every case is a row of the table in
//! docs/SIMULATION.md, which this prints anew. A case fails when it is further from the measurement than that
//! table says. They take minutes, so they run with
//! `cargo test --release -p ecad-sim --test measured -- --ignored --nocapture --test-threads=1`.
//! The lines that start with SHARES are for `after_one_reading.py`, which tells what one measured temperature does for
//! the others.
//!
//! - `chalmers`, `ipc_2152` and `wide_tracks` are tracks warmed by their own current, and `tracks_and_vias` adds a via.
//! - `usu` has tracks and power resistors on one board. `one_inch_pad` has thermocouples all over a board.
//! - `packages`, `regulators` and `six_sizes` are parts measured from the inside. `eveloy` is up to fifteen of them on one
//!   board, in still and in moving air.
//! - `flow_simulations` and `via_block` are simulations by others, for what nobody has measured.

mod chalmers;
mod eveloy;
mod flow_simulations;
mod ipc_2152;
mod one_inch_pad;
mod packages;
mod regulators;
mod six_sizes;
#[path = "../small_boards/mod.rs"]
mod small_boards;
mod tracks_and_vias;
mod usu;
mod via_block;
mod wide_tracks;

use ecad_model::*;
use ecad_sim::*;
use small_boards::*;

pub(crate) const B: LayerId = LayerId(1);

/// Two readings of one case differ by this much between machines, as a share.
const SPARE: f64 = 0.005;

/// Kelvin above the air, and how far either way the answer itself says it may be off.
pub(crate) struct Rise {
    pub kelvin: f64,
    pub within: f64,
    /// What that range comes from.
    pub shares: [f64; 6],
}

/// A rise in an answer, with the doubt of its hottest place.
pub(crate) fn rise_in(h: &Heat, s: &Setup, kelvin: f64) -> Rise {
    let hot = &h.hottest[0];
    let within = hot.within / (hot.celsius - s.air.ambient_c) * kelvin;
    Rise {
        kelvin,
        within,
        shares: hot.shares,
    }
}

/// The rows of one source.
pub(crate) struct Table {
    source: &'static str,
    worse: Vec<String>,
}

impl Table {
    pub(crate) fn new(source: &'static str) -> Self {
        Self { source, worse: vec![] }
    }

    /// Prints the kelvin worked out for a case beside those measured, and holds the difference against the record.
    pub(crate) fn row(&mut self, case: &str, ours: Rise, measured: f64) {
        let start = format!("| {} | {case} |", self.source);
        let Rise { kelvin, within, shares } = ours;
        let off = kelvin / measured - 1.0;
        // The page is read again below, and one decimal of a small rise would hide its error.
        let places = if measured < 10.0 { 2 } else { 1 };
        println!(
            "\n{start} {measured:.places$} K | {kelvin:.places$} ± {within:.places$} K | {:+.0} % |",
            off * 100.0
        );
        println!("SHARES {start} {shares:?}");
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/SIMULATION.md");
        let page = std::fs::read_to_string(file).unwrap();
        let known = page.lines().find_map(|l| l.strip_prefix(&start)).map(recorded);
        if known.is_none_or(|known| off.abs() > known.abs() + SPARE) {
            self.worse.push(format!("{case}: {:+.1} %", off * 100.0));
        }
    }

    pub(crate) fn finish(self) {
        assert!(
            self.worse.is_empty(),
            "worse than docs/SIMULATION.md says: {:?}",
            self.worse
        );
    }
}

/// The error behind the two temperatures in a row of the page.
fn recorded(rest: &str) -> f64 {
    let kelvin = |i: usize| {
        let cell = rest.split('|').nth(i).unwrap();
        cell.split_whitespace().next().unwrap().parse::<f64>().unwrap()
    };
    kelvin(1) / kelvin(0) - 1.0
}

/// A steady current from pad 1 to pad 2 of X.
pub(crate) fn driven(mut s: Setup, amps: f64) -> Setup {
    s.sources = vec![Supply {
        name: "S".into(),
        volts: 10.0,
        from: pins("X", "1", "A"),
        ..Default::default()
    }];
    s.loads = vec![Load {
        name: "L".into(),
        draws: Demand::Amps(amps),
        from: pins("X", "2", "A"),
        ..Default::default()
    }];
    s
}

pub(crate) fn run(b: &Board, s: &Setup) -> (Power, Heat) {
    let r = Solver::new(b)
        .solve(s, Study::Both, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    ((*r.power.unwrap()).clone(), (*r.heat.unwrap()).clone())
}

/// A straight track along the board with a round land at each end, from `x0` to `x1` at height `y`.
pub(crate) fn straight(b: &mut Board, layer: LayerId, mm: f64, [x0, x1, y]: [f64; 3], land: f64) {
    track(b, A, layer, mm, Point::mm(x0, y), Point::mm(x1, y));
    let p = |n, x| smd(n, Point::mm(x, y), PadShape::Circle, land, land, A, layer);
    add(b, part("X", Point::ZERO, vec![p("1", x0), p("2", x1)]));
}

/// The rise on average over a length of a straight track.
pub(crate) fn mean_rise(h: &Heat, s: &Setup, layer: LayerId, [x0, x1, y]: [f64; 3]) -> Rise {
    let at = |i: usize| h.at(layer, Point::mm(x0 + (x1 - x0) * (i as f64 + 0.5) / 50.0, y));
    let mean = (0..50).map(|i| at(i).unwrap()).sum::<f64>() / 50.0;
    rise_in(h, s, mean - s.air.ambient_c)
}

/// A part that gives off some watts and nothing else. `more` changes the setup.
pub(crate) fn warmed(b: &Board, name: &str, watts: f64, more: impl Fn(&mut Setup)) -> (Setup, Heat) {
    let mut s = Setup {
        parts: vec![PartHeat {
            part: name.into(),
            watts,
            ..Default::default()
        }],
        ..Default::default()
    };
    more(&mut s);
    let r = Solver::new(b)
        .solve(&s, Study::Heat, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    let heat = (*r.heat.unwrap()).clone();
    (s, heat)
}
