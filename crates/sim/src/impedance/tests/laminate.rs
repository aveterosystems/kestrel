//! Laminates whose dielectric constant changes with frequency, by Djordjevic and Sarkar.

use std::f64::consts::PI;
use std::sync::Arc;

use ecad_model::{Board, DielectricModel, LayerId, StackKind, mm};

use super::Sheet::{Copper, Core};
use super::{Sheet, board, compare};
use crate::impedance::laminate::Laminate;
use crate::impedance::{Line, Mode, Stackup, solve};

/// What `crates/sim/tests/laminate.py` prints from scikit-rf: frequency, dielectric constant and loss tangent.
type Figures = [(f64, f64, f64); 8];
const SCIKIT_RF: [((f64, f64, f64), Figures); 3] = [
    (
        (4.4, 0.02, 1e9),
        [
            (1e3, 5.155045188805, 0.008540770348836),
            (1e5, 4.916312856171, 0.01779698471343),
            (1e7, 4.65815781518, 0.0189023110396),
            (1e8, 4.529078893992, 0.01944102762504),
            (1e9, 4.4, 2.0e-2),
            (1e10, 4.270923853001, 0.02048632749241),
            (5e10, 4.180768741121, 0.02039231001579),
            (1e12, 4.032191520367, 0.01091913835765),
        ],
    ),
    (
        (3.66, 0.0037, 1e10),
        [
            (1e3, 3.796838637487, 0.001794751192922),
            (1e5, 3.759889176142, 0.003601701902793),
            (1e7, 3.719933592401, 0.003663454368064),
            (1e8, 3.699955583741, 0.003683235287439),
            (1e9, 3.679977579289, 0.003701130254033),
            (1e10, 3.66, 3.7e-3),
            (5e10, 3.646046369234, 0.003619072244393),
            (1e12, 3.623050538655, 0.001880840634503),
        ],
    ),
    (
        (4.0, 0.008, 1e6),
        [
            (1e3, 4.133748538048, 0.003873047049863),
            (1e5, 4.046936780727, 0.007861887509083),
            (1e7, 3.953062220367, 0.008099584849843),
            (1e8, 3.906124430844, 0.008196913190411),
            (1e9, 3.85918665121, 0.008291902644814),
            (1e10, 3.812249870483, 0.008345875219983),
            (5e10, 3.779466193436, 0.008202748787535),
            (1e12, 3.725438113162, 0.004297535509609),
        ],
    ),
];

#[test]
fn laminates_are_as_scikit_rf_has_them() {
    for ((permittivity, loss, given), figures) in SCIKIT_RF {
        let laminate = Laminate::fit(permittivity, loss, given).unwrap();
        for (hertz, constant, tangent) in figures {
            let (real, lost) = laminate.at(hertz);
            assert!(
                (real / constant - 1.0).abs() < 1e-11,
                "{permittivity} at {hertz:e}: {real} for {constant}"
            );
            let ours = lost / real;
            assert!(
                (ours / tangent - 1.0).abs() < 1e-9,
                "{permittivity} at {hertz:e}: {ours} for {tangent}"
            );
        }
    }
    // KiCad's own test of FR-4 (qa/tests/common/transline_calculations/test_djordjevic_sarkar.cpp).
    let laminate = Laminate::fit(4.4, 0.02, 1e9).unwrap();
    assert!((laminate.slope - 0.05606).abs() < 0.05606e-4);
    assert_eq!(Laminate::fit(4.4, 0.0, 1e9), None);
    assert_eq!(Laminate::fit(4.4, 0.02, 1e13), None);
    assert_eq!(Laminate::fit(4.4, 0.02, 999.0), None);
}

/// The real part follows from the imaginary one by Kramers and Kronig, which is what makes the model causal:
/// ε′(f) − ε′(∞) = 2/π ∫₀^∞ (x ε″(x) − f ε″(f)) / (x² − f²) dx. The second term takes away the pole, and adds
/// nothing, as its principal value is zero.
#[test]
fn the_real_part_follows_from_the_loss() {
    let laminate = Laminate::fit(4.4, 0.02, 1e9).unwrap();
    let far = laminate.at(1e30).0;
    let (from, to, steps) = ((1e-6f64).ln(), (1e20f64).ln(), 400_000);
    let step = (to - from) / steps as f64;
    for hertz in [1e4, 1e6, 1e8, 1e9, 1e10, 1e11] {
        let here = hertz * laminate.at(hertz).1;
        // Halfway between steps, so that no step falls on the pole.
        let sum: f64 = (0..steps)
            .map(|i| {
                let x = (from + (i as f64 + 0.5) * step).exp();
                (x * laminate.at(x).1 - here) / (x * x - hertz * hertz) * x * step
            })
            .sum();
        let truth = laminate.at(hertz).0 - far;
        compare(
            &format!("Kramers-Kronig at {hertz:e} Hz, ε′ − ε∞"),
            2.0 / PI * sum,
            truth,
            0.1,
        );
    }
}

/// Within the band the constant falls by m ln 10 each decade, with m = εr tan δ / (π/2) there: 2.93 % at a loss
/// tangent of 0.02, the "about 3 %" that docs/SIGNALS.md quotes.
#[test]
fn the_constant_falls_about_three_per_cent_a_decade() {
    let laminate = Laminate::fit(4.4, 0.02, 1e9).unwrap();
    let fall = laminate.at(1e8).0 / laminate.at(1e9).0 - 1.0;
    compare(
        "Fall from 100 MHz to 1 GHz, % of 4.4",
        fall * 100.0,
        0.02 * 2.0 * 10f64.ln() / PI * 100.0,
        0.5,
    );
}

/// A line on laminates that change with frequency, against the same line solved again with the constants and loss
/// tangents that those laminates have at each frequency. Two cores given at different frequencies, and air above.
#[test]
fn lines_follow_their_laminates() {
    let microstrip = [Copper(35.0, 0.0), Core(100.0, 4.4, 0.02), Copper(35.0, 0.0)];
    let stripline = [
        Copper(35.0, 0.0),
        Core(150.0, 4.4, 0.02),
        Copper(18.0, 0.0),
        Core(200.0, 3.66, 0.0037),
        Copper(35.0, 0.0),
    ];
    let given = [1e9, 1e10];
    let lines = [
        (
            "Microstrip",
            &microstrip[..],
            Line::single(LayerId(0), mm(0.18), &[LayerId(1)]),
        ),
        (
            "Stripline",
            &stripline[..],
            Line::single(LayerId(1), mm(0.12), &[LayerId(0), LayerId(2)]),
        ),
    ];
    for (name, sheets, line) in lines {
        let line = Line { masked: false, ..line };
        let wide = mode(&wideband(board(sheets), given), &line);
        for hertz in [1e7, 1e8, 1e10, 5e10] {
            let truth = mode(&at_frequency(sheets, given, hertz), &line).at(hertz);
            let found = wide.at(hertz);
            compare(
                &format!("{name} at {hertz:e} Hz, impedance"),
                found.impedance,
                truth.impedance,
                0.01,
            );
            compare(
                &format!("{name} at {hertz:e} Hz, delay, ns/m"),
                found.delay * 1e9,
                truth.delay * 1e9,
                0.01,
            );
            let (loss, real) = (found.dielectric_loss, truth.dielectric_loss);
            compare(&format!("{name} at {hertz:e} Hz, dielectric loss"), loss, real, 0.2);
        }
        // The figures of the mode itself are those at 1 GHz.
        let reference = mode(&at_frequency(sheets, given, 1e9), &line);
        compare(
            &format!("{name}, impedance of the mode"),
            wide.impedance,
            reference.impedance,
            1e-6,
        );
        compare(
            &format!("{name}, delay of the mode, ns/m"),
            wide.delay * 1e9,
            reference.delay * 1e9,
            1e-6,
        );
    }
}

fn mode(board: &Board, line: &Line) -> Mode {
    let mut stack = Stackup::new(board).unwrap();
    stack.taper = 0.0;
    solve(&stack, &line.section()).unwrap().tracks.remove(0)
}

/// Every insulation by Djordjevic and Sarkar, each given at the next of `given`.
fn wideband(mut board: Board, given: [f64; 2]) -> Board {
    let insulation = |s: &&mut ecad_model::StackLayer| matches!(s.kind, StackKind::Core | StackKind::Prepreg);
    for (sheet, hertz) in Arc::make_mut(&mut board.stackup)
        .iter_mut()
        .filter(insulation)
        .zip(given)
    {
        sheet.dielectric_model = DielectricModel::DjordjevicSarkar;
        sheet.spec_frequency = Some(hertz);
    }
    board
}

/// The same insulation, each with the figures it has at one frequency.
fn at_frequency(sheets: &[Sheet], given: [f64; 2], hertz: f64) -> Board {
    let mut given = given.into_iter();
    let moved = sheets.iter().map(|sheet| match *sheet {
        Core(t, e, d) => {
            let (real, lost) = Laminate::fit(e, d, given.next().unwrap()).unwrap().at(hertz);
            Core(t, real, lost / real)
        }
        other => other,
    });
    board(&moved.collect::<Vec<_>>())
}
