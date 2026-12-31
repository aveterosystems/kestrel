//! Figures others have published, from their own solvers or from measurement.

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core, Prepreg};
use super::{Sheet, compare, square_stack};
use crate::impedance::{Line, Section, Stackup, Strip, solve};

const TOP: LayerId = LayerId(0);
const NEXT: LayerId = LayerId(1);

fn um(length: f64) -> i64 {
    mm(length * 1e-3)
}

/// Tracks 35 µm thick that lose `taper` micrometres on each side.
fn tapered(sheets: &[Sheet], taper: f64) -> Stackup {
    let mut stack = square_stack(sheets);
    stack.taper = taper / 35.0;
    stack
}

/// Staniforth and Gaudion (Polar Instruments), "The Effect of Etch Taper, Prepreg and Resin Flow on
/// the Value of the Differential Impedance", IPC Printed Circuits Expo 2002, tables 1 to 3.
#[test]
fn differential_pairs_by_polar() {
    let pair = |stack: &Stackup, layer: LayerId, planes: &[LayerId]| {
        let line = Line::pair(layer, um(75.0), um(100.0), planes);
        let answer = solve(stack, &line.section()).unwrap();
        answer.pair.unwrap().differential.impedance
    };
    for (taper, truth) in [(0.0, 99.2565), (5.0, 102.293), (10.0, 104.998)] {
        let stack = tapered(
            &[
                Prepreg(65.0, 4.2, 0.0),
                Copper(35.0, 0.0),
                Core(500.0, 4.2, 0.0),
                Copper(35.0, 0.0),
            ],
            taper,
        );
        compare(
            &format!("Embedded pair, taper {taper} µm"),
            pair(&stack, TOP, &[NEXT]),
            truth,
            0.2,
        );
    }
    for (core, prepreg, height, truth) in [
        (4.2, 4.2, 100.0, 74.114),
        (4.2, 3.8, 100.0, 76.469),
        (4.5, 3.9, 100.0, 74.849),
        (4.2, 4.2, 500.0, 96.825),
        (4.2, 3.8, 500.0, 99.752),
        (4.5, 3.9, 500.0, 97.576),
    ] {
        let sheets = |above: f64| {
            [
                Copper(35.0, 0.0),
                Prepreg(above, prepreg, 0.0),
                Copper(35.0, 0.0),
                Core(height, core, 0.0),
                Copper(35.0, 0.0),
            ]
        };
        // Their height above the core includes the track. The other reading is 8 % off.
        let stack = tapered(&sheets(height - 35.0), 5.0);
        let here = pair(&stack, NEXT, &[TOP, LayerId(2)]);
        compare(
            &format!("Stripline pair {core}/{prepreg}, {height} µm"),
            here,
            truth,
            0.2,
        );
    }
}

/// Delbare and De Zutter, IEEE Trans. MTT 37, 1989, as quoted by Musa and Sadiku, "Calculating the
/// Capacitance and Inductance of Multiconductor Transmission Lines", 2008, table 4.
#[test]
fn three_lines_on_two_layers() {
    let stack = square_stack(&[
        Copper(70.0, 0.0),
        Prepreg(30.0, 3.2, 0.0),
        Copper(70.0, 0.0),
        Core(200.0, 4.3, 0.0),
        Copper(35.0, 0.0),
    ]);
    let strip = |layer: LayerId, left: f64| Strip {
        layer,
        left: um(left),
        right: um(left + 350.0),
    };
    let section = Section {
        tracks: vec![strip(NEXT, 0.0), strip(TOP, 500.0), strip(TOP, 1000.0)],
        returns: vec![Strip::plane(LayerId(2))],
        floating: vec![],
        masked: false,
    };
    let answer = solve(&stack, &section).unwrap();
    let cells = [(0, 0), (0, 1), (1, 1), (0, 2), (1, 2), (2, 2)];
    let farads = [142.09, -21.765, 93.529, -0.8920, -18.098, 87.962];
    let henries = [277.7, 87.8, 328.6, 36.8, 115.8, 338.0];
    for (&(i, j), (c, l)) in cells.iter().zip(farads.into_iter().zip(henries)) {
        compare(
            &format!("Three lines, C{}{} pF/m", i + 1, j + 1),
            answer.capacitance[i][j] * 1e12,
            c,
            0.5,
        );
        compare(
            &format!("Three lines, L{}{} nH/m", i + 1, j + 1),
            answer.inductance[i][j] * 1e9,
            l,
            0.2,
        );
    }
}

/// Bert Simonovich, "Use a 2D Field Solver to Accurately Predict Characteristic Impedance", Signal
/// Integrity Journal: 45.18 ohms by Polar's Si9000 and 45.5 +/- 0.5 ohms measured.
#[test]
fn a_measured_microstrip() {
    let mil = 25.4;
    let stack = square_stack(&[
        Copper(1.4 * mil, 0.0),
        Core(56.2 * mil, 4.39, 0.0),
        Copper(1.4 * mil, 0.0),
    ]);
    let line = Line {
        masked: false,
        ..Line::single(TOP, um(125.0 * mil), &[NEXT])
    };
    let line = &solve(&stack, &line.section()).unwrap().tracks[0];
    compare("Microstrip 125 mil, against Si9000", line.impedance, 45.18, 0.5);
    compare("Microstrip 125 mil, measured", line.impedance, 45.5, 1.5);
    compare("Microstrip 125 mil, effective constant", line.permittivity, 3.349, 0.5);
}
