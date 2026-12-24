//! Loss against frequency.

use std::f64::consts::PI;

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core};
use super::{Sheet, compare, square_stack};
use crate::impedance::{Line, Mode, solve};

const TOP: LayerId = LayerId(0);
const NEXT: LayerId = LayerId(1);

fn track(sheets: &[Sheet], line: Line) -> Mode {
    let line = Line { masked: false, ..line };
    solve(&square_stack(sheets), &line.section()).unwrap().tracks.remove(0)
}

fn microstrip(width: f64, thick: f64, height: f64, constant: f64, rough: f64) -> Mode {
    let sheets = [Copper(thick, rough), Core(height, constant, 0.02), Copper(35.0, rough)];
    track(&sheets, Line::single(TOP, mm(width * 1e-3), &[NEXT]))
}

/// `crates/sim/tests/skin_effect.py` lets current go anywhere in the copper. These are its figures,
/// in ohms per metre, for 1, 10, 30, 100 and 300 MHz, 1 and 3 GHz.
#[test]
fn copper_loss_from_steady_current_to_thin_skin() {
    let stripline = [
        Copper(35.0, 0.0),
        Core(150.0, 4.3, 0.0),
        Copper(18.0, 0.0),
        Core(150.0, 4.3, 0.0),
        Copper(35.0, 0.0),
    ];
    let cases = [
        (
            microstrip(150.0, 35.0, 100.0, 4.3, 0.0),
            [3.786, 4.941, 7.499, 13.494, 23.052, 41.851, 72.404],
        ),
        (
            microstrip(75.0, 18.0, 60.0, 4.3, 0.0),
            [13.453, 14.583, 17.811, 26.645, 44.852, 80.825, 138.985],
        ),
        (
            microstrip(300.0, 35.0, 200.0, 4.3, 0.0),
            [1.974, 2.761, 4.212, 7.677, 13.171, 23.968, 41.507],
        ),
        (
            track(&stripline, Line::single(NEXT, mm(0.12), &[TOP, LayerId(2)])),
            [8.369, 9.149, 11.373, 16.603, 28.044, 50.633, 87.077],
        ),
    ];
    for (i, (line, truth)) in cases.iter().enumerate() {
        for (megahertz, truth) in [1.0, 10.0, 30.0, 100.0, 300.0, 1000.0, 3000.0].iter().zip(truth) {
            let limit = if *megahertz < 100.0 { 7.0 } else { 2.5 };
            let here = line.losses.resistance(megahertz * 1e6);
            compare(
                &format!("Resistance {i} at {megahertz} MHz, ohms/m"),
                here,
                *truth,
                limit,
            );
        }
    }
}

/// From the same script: nanohenries per metre at 10, 30, 100 and 300 MHz, 1 and 3 GHz.
#[test]
fn the_field_inside_copper_adds_inductance() {
    let cases = [
        (
            microstrip(150.0, 35.0, 100.0, 4.3, 0.0),
            [360.3, 343.6, 328.4, 319.7, 314.3, 311.5],
        ),
        (
            microstrip(75.0, 18.0, 60.0, 4.3, 0.0),
            [409.6, 392.9, 373.4, 359.5, 349.2, 343.9],
        ),
        (
            microstrip(300.0, 35.0, 200.0, 4.3, 0.0),
            [353.1, 343.1, 334.4, 329.4, 326.3, 324.7],
        ),
    ];
    for (i, (line, truth)) in cases.iter().enumerate() {
        for (megahertz, truth) in [10.0, 30.0, 100.0, 300.0, 1000.0, 3000.0].iter().zip(truth) {
            let limit = if *megahertz < 100.0 { 4.0 } else { 1.5 };
            let here = line.losses.inductance(megahertz * 1e6) * 1e9;
            compare(&format!("Inductance {i} at {megahertz} MHz, nH/m"), here, *truth, limit);
        }
        println!(
            "{:.2} ohms for edges, {:.2} at 100 MHz, {:.2} at 1 GHz",
            line.impedance,
            line.at(1e8).impedance,
            line.at(1e9).impedance
        );
    }
}

#[test]
fn dielectric_loss_follows_the_field() {
    // Uniform filling: the loss is that of the material, whatever the shape.
    let sheets = [
        Copper(35.0, 0.0),
        Core(150.0, 4.3, 0.02),
        Copper(18.0, 0.0),
        Core(300.0, 4.3, 0.02),
        Copper(35.0, 0.0),
    ];
    let line = track(&sheets, Line::single(NEXT, mm(0.12), &[TOP, LayerId(2)]));
    let truth = 8.685_89 * PI * 1e9 * line.at(1e9).delay * 0.02;
    compare(
        "Stripline, dielectric loss, dB/m",
        line.at(1e9).dielectric_loss,
        truth,
        1.0,
    );

    // Mixed: only the share of the field that a small change of the constant moves counts.
    let [less, line, more] = [4.25, 4.3, 4.35].map(|e| microstrip(150.0, 35.0, 100.0, e, 0.0));
    let slope = (more.permittivity - less.permittivity) / 0.1;
    let truth = 8.685_89 * PI * 1e9 * line.at(1e9).delay * 0.02 * 4.3 / line.permittivity * slope;
    compare(
        "Microstrip, dielectric loss, dB/m",
        line.at(1e9).dielectric_loss,
        truth,
        1.0,
    );
}

#[test]
fn rough_copper_loses_up_to_twice_as_much() {
    let [smooth, rough] = [0.0, 2.0].map(|r| microstrip(150.0, 35.0, 100.0, 4.3, r));
    let more = |hertz: f64| rough.at(hertz).copper_loss / smooth.at(hertz).copper_loss;
    assert!(more(1e6) < 1.01, "{}", more(1e6));
    // Hammerstad: 1 + 2/π atan(1.4 (2 / 2.090)²) at 1 GHz.
    compare("Rough copper at 1 GHz, times smooth", more(1e9), 1.5782, 0.5);
    assert!((1.95..2.0).contains(&more(1e11)), "{}", more(1e11));
}
