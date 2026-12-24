//! How long an answer takes. Run alone, in release, on a machine with little else to do:
//! `cargo test --release -p ecad-sim --lib impedance::tests::speed -- --ignored --nocapture`.

use std::time::Instant;

use ecad_model::{LayerId, mm};

use super::behaviour::{four_layers, usual_lines};
use crate::impedance::{Line, find_width, impedance_by_width, solve};

/// The best of a few runs, in milliseconds.
fn best(mut work: impl FnMut()) -> f64 {
    let one = |work: &mut dyn FnMut()| {
        let start = Instant::now();
        work();
        start.elapsed().as_secs_f64() * 1e3
    };
    (0..10).map(|_| one(&mut work)).fold(f64::INFINITY, f64::min)
}

#[test]
#[ignore = "only means something in release, on a quiet machine"]
fn speed() {
    let stack = four_layers();
    for (name, line) in usual_lines() {
        let one = best(|| drop(solve(&stack, &line.section()).unwrap()));
        let search = best(|| drop(find_width(&stack, &line, line_ohms(name), mm(0.05)..=mm(3.0))));
        println!("{name:<28} {one:6.1} ms, width found in {search:6.1} ms");
        assert!(one < 50.0 && search < 300.0, "{name}");
    }
    let widths: Vec<_> = (1..=50).map(|i| mm(0.02 * f64::from(i))).collect();
    let line = Line::pair(LayerId(0), 0, mm(0.1), &[LayerId(1)]);
    let chart = best(|| drop(impedance_by_width(&stack, &line, &widths).unwrap()));
    println!("Chart of 50 widths of a pair: {chart:.1} ms");
}

fn line_ohms(name: &str) -> f64 {
    if name.to_lowercase().contains("pair") {
        80.0
    } else {
        45.0
    }
}
