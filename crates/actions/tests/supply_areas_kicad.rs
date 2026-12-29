//! What pouring the supplies of placed boards does to them: each board is routed by the program alone, without and with
//! `supply_areas` of `route_nets`. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test supply_areas_kicad -- --ignored --nocapture`.
//!
//! - `SUPPLIES_ON` names other boards, divided by commas. Loads are read from the simulation file beside a board. One
//!   without gets an ampere from each supply, shared by what it feeds
//! - `SUPPLIES_OUT` is a folder for the boards that come of it

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
mod common;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;
mod poured;

use std::path::PathBuf;

use poured::{Arm, Bench, Figures};

const BOARDS: [&str; 3] = [
    "demos/stickhub/StickHub.kicad_pcb",
    "demos/cm5_minima/CM5_MINIMA_3.kicad_pcb",
    "demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
];

fn paths() -> Vec<PathBuf> {
    match std::env::var("SUPPLIES_ON") {
        Ok(names) => names.split(',').map(PathBuf::from).collect(),
        Err(_) => BOARDS
            .iter()
            .map(|path| boards::corpus().join("kicad").join(path))
            .collect(),
    }
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn supplies_in_areas_cost_no_connection() {
    println!("{}", Figures::HEAD);
    let mut worse = Vec::new();
    for path in paths() {
        let bench = Bench::read(&path);
        let without = bench.route(Arm::Tracks);
        println!("{without}");
        let arms = [Arm::Areas, Arm::PowerLayer];
        for arm in arms.into_iter().take(if bench.has_inner_layers() { 2 } else { 1 }) {
            let with = bench.route(arm);
            println!("{with}");
            worse.extend(with.worse_than(&without));
        }
    }
    assert!(worse.is_empty(), "{worse:#?}");
}
