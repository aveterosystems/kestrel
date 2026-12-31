//! A buffer of an IBIS model on a line without loss, against the lattice diagram (L. V. Bewley, Traveling Waves on
//! Transmission Systems, 1933). Equal pullup and pulldown resistors that share the switching between them are a
//! source of ku·supply behind one resistor, whose echoes are known exactly.

use std::fmt::Write;
use std::sync::atomic::AtomicBool;

use super::run::run_with;
use super::*;
use crate::ibis::{Buffer, Corner, Die, Switching, read};

const SUPPLY: f64 = 3.3;
const DRIVER: f64 = 25.0;
const LINE: f64 = 60.0;
/// No whole number of steps, so that rounding to them shows.
const LONG: f64 = 437.3e-12;
/// The ramp switches over its 20 to 80 % time over 0.6, as kibis.cpp reads it.
const WHOLE: f64 = 1e-9;
/// The largest difference allowed, as a share of the supply.
const OFF: f64 = 1e-3;

/// A driver with equal pullup and pulldown resistors, switched by its ramp alone.
fn resistive() -> String {
    let mut text = String::from(
        "[IBIS Ver] 3.2\n[File Name] resistive.ibs\n[File Rev] 1\n[Component] R\n[Manufacturer] Nobody\n\
         [Package]\nR_pkg 0 NA NA\nL_pkg 0 NA NA\nC_pkg 0 NA NA\n[Pin] signal_name model_name\n1 OUT driver\n\
         [Model] driver\nModel_type Output\nC_comp 0 NA NA\n[Voltage Range] 3.3 NA NA\n[Pulldown]\n",
    );
    let volts = [-6.6, 0.0, 6.6];
    for v in volts {
        let _ = writeln!(text, "{v} {:e} NA NA", v / DRIVER);
    }
    text += "[Pullup]\n";
    for v in volts {
        let _ = writeln!(text, "{v} {:e} NA NA", -v / DRIVER);
    }
    text + "[Ramp]\ndV/dt_r 1.98/0.6n NA NA\ndV/dt_f 1.98/0.6n NA NA\n[End]\n"
}

/// The far, open end of the line behind the driver and a resistor in series, by its echoes.
fn lattice(seconds: f64, series: f64) -> f64 {
    let source = DRIVER + series;
    let near = (source - LINE) / (source + LINE);
    let ku = |t: f64| (t / WHOLE).clamp(0.0, 1.0);
    let echo = |k: i32| {
        let late = LONG * f64::from(2 * k + 1);
        LINE / (source + LINE) * 2.0 * near.powi(k) * SUPPLY * ku(seconds - late)
    };
    (0..200).map(echo).sum()
}

#[test]
fn a_resistive_buffer_rings_as_the_lattice_diagram_says() {
    let (ibis, _) = read(resistive().as_bytes()).unwrap();
    let model = &ibis.models[0];
    let buffer = Buffer::new(model, Corner::Typical);
    for series in [0.0, 22.0, 75.0] {
        let edge = Edge::from_10_to_90(0.8 * WHOLE);
        let step = edge.long_rise() / FINE;
        let switching = Switching::new(model, &buffer, Corner::Typical, true);
        let die = Die::new(buffer.clone(), switching, [0.0; 3], step).with_series(series);
        let network = Network {
            places: 2,
            lines: vec![Line {
                ends: [0, 1],
                parts: vec![Part {
                    delay: LONG,
                    ohms: LINE,
                    resistance: 0.0,
                }],
            }],
            driver: Driver {
                place: 0,
                ohms: DRIVER,
                edge,
            },
            loads: vec![],
            dies: vec![(0, die)],
        };
        let run = run_with(&network, &[1], step, &AtomicBool::new(false)).unwrap();
        assert!(run.quiet && run.fine[0].len() > 100);
        let off = |(n, volts): (usize, &f32)| (f64::from(*volts) - lattice(run.first + step * n as f64, series)).abs();
        let most = run.fine[0].iter().enumerate().map(off).fold(0.0, f64::max) / SUPPLY;
        println!("behind {series} Ω: {:.4} % of the supply", most * 100.0);
        assert!(most < OFF, "{series}: {most}");
        assert!(
            (run.levels[1] - SUPPLY).abs() < 1e-9 && run.levels[0].abs() < 1e-9,
            "{:?}",
            run.levels
        );
    }
}
