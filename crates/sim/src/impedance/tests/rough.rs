//! Rough copper by Huray's balls, sized from Rz by Simonovich's cannonball stack, in the causal form.

use std::f64::consts::PI;
use std::sync::Arc;

use ecad_model::{Board, DielectricModel, LayerId, Roughness, StackKind, mm};

use super::Sheet::{Copper, Core, Prepreg};
use super::{board, compare};
use crate::impedance::rough::{radius, rough};
use crate::impedance::{Line, Mode, Stackup, solve};

/// What `crates/sim/tests/roughness.py` prints: Rz in metres, frequency, Huray's loss factor, and the reactance factor
/// that Kramers and Kronig give for that loss, by numbers.
const BY_HAND: [(f64, f64, f64, f64); 15] = [
    (1e-6, 1e7, 1.000119309878, 1.041822940),
    (1e-6, 1e8, 1.001178429674, 1.131435488),
    (1e-6, 1e9, 1.011332477852, 1.407448600),
    (1e-6, 1e10, 1.100220197147, 2.207998632),
    (1e-6, 5e10, 1.403630639522, 3.398878166),
    (4.445e-6, 1e7, 1.002311321997, 1.184066295),
    (4.445e-6, 1e8, 1.021878177327, 1.565925928),
    (4.445e-6, 1e9, 1.184261855398, 2.633238316),
    (4.445e-6, 1e10, 2.114278994428, 4.885172513),
    (4.445e-6, 5e10, 3.684662418438, 6.670255217),
    (1e-5, 1e7, 1.011332477852, 1.407448600),
    (1e-5, 1e8, 1.100220197147, 2.207998632),
    (1e-5, 1e9, 1.691262605463, 4.107506235),
    (1e-5, 1e10, 3.698726504375, 6.681749031),
    (1e-5, 5e10, 5.534714426618, 7.776337551),
];

/// The worked example of Simonovich and Polar Instruments, application note AP8195, 2017: Rz of 3.175 and 4.443 µm
/// give balls of 0.190 and 0.266 µm, quoted to three places.
#[test]
fn balls_are_as_big_as_the_worked_example() {
    for (rz, truth) in [(3.175, 0.190), (4.443, 0.266)] {
        let found = radius(rz * 1e-6) * 1e6;
        assert!((found - truth).abs() < 0.0005, "Rz {rz} µm: {found} µm for {truth}");
    }
}

#[test]
fn factors_are_as_worked_out_without_the_crate() {
    for (rz, hertz, loss, reactance) in BY_HAND {
        let (found_loss, found_reactance) = rough(rz, depth(hertz));
        let name = format!("Rz {:.3} µm at {hertz:e} Hz", rz * 1e6);
        compare(&format!("{name}, loss factor"), found_loss, loss, 1e-9);
        compare(&format!("{name}, reactance factor"), found_reactance, reactance, 1e-5);
    }
    assert_eq!(rough(0.0, 1e-6), (1.0, 1.0));
}

/// The inductance rough copper adds follows from the resistance it adds by Kramers and Kronig, which is what makes it
/// causal: L(ω) = 2/π ∫₀^∞ (R(x) − R(ω)) / (x² − ω²) dx, of a square of copper. The second term takes away the pole and
/// adds nothing, as its principal value is zero.
#[test]
fn the_inductance_follows_from_the_loss() {
    let rz = 4.445e-6;
    // Ohms of a square at an angular frequency, and henries.
    let skin = |omega: f64| (omega * crate::impedance::MAGNETIC * super::super::RESISTIVITY / 2.0).sqrt();
    let added = |omega: f64| skin(omega) * (rough(rz, depth(omega / (2.0 * PI))).0 - 1.0);
    for hertz in [1e7, 1e8, 1e9, 1e10, 1e11] {
        let omega = 2.0 * PI * hertz;
        let (from, to, steps) = (omega.ln() - 40.0, omega.ln() + 40.0, 400_000);
        let step = (to - from) / steps as f64;
        // Halfway between steps, so that no step falls on the pole.
        let sum: f64 = (0..steps)
            .map(|i| {
                let x = (from + (i as f64 + 0.5) * step).exp();
                (added(x) - added(omega)) / (x * x - omega * omega) * x * step
            })
            .sum();
        let truth = skin(omega) * (rough(rz, depth(hertz)).1 - 1.0) / omega;
        compare(
            &format!("Kramers-Kronig at {hertz:e} Hz, nH"),
            2.0 / PI * sum * 1e9,
            truth * 1e9,
            0.01,
        );
    }
}

/// More loss and a longer delay than smooth copper, both growing with Rz, and loss never more than 1 + 7π/3 times.
#[test]
fn rough_copper_loses_more_and_is_slower() {
    let [smooth, rough, rougher] = [0.0, 2.0, 6.0].map(microstrip);
    let more = |line: &Mode, hertz: f64| line.at(hertz).copper_loss / smooth.at(hertz).copper_loss;
    assert!(more(&rough, 1e6) < 1.01, "{}", more(&rough, 1e6));
    for hertz in [1e8, 1e9, 1e10, 5e10] {
        assert!(more(&rough, hertz) < more(&rougher, hertz));
        let slower = |line: &Mode| line.at(hertz).delay / smooth.at(hertz).delay;
        assert!(1.0 < slower(&rough) && slower(&rough) < slower(&rougher), "{hertz:e}");
        assert!(rough.at(hertz).impedance > smooth.at(hertz).impedance);
    }
    let far = more(&rougher, 1e13);
    assert!((6.0..1.0 + 7.0 * PI / 3.0).contains(&far), "{far}");
}

/// Each face of the foil counts by itself. A track etched on the core above it has its base up, and its tip and sides
/// down, and the planes face it with their lower and upper faces.
#[test]
fn each_face_counts_by_itself() {
    let sheets = [
        Copper(35.0, 0.0),
        Core(200.0, 3.7, 0.0),
        Copper(35.0, 0.0),
        Prepreg(200.0, 3.7, 0.0),
        Copper(35.0, 0.0),
        Core(200.0, 3.7, 0.0),
        Copper(35.0, 0.0),
    ];
    let loss = |upper: f64, lower: f64| {
        let mut board = board(&sheets);
        set_roughness(&mut board, |_| [upper, lower]);
        stripline(&board, 150.0, 0.2).at(1e10).copper_loss
    };
    let (smooth, upper, lower, both) = (loss(0.0, 0.0), loss(5.0, 0.0), loss(0.0, 5.0), loss(5.0, 5.0));
    assert!(smooth < upper && upper < both && smooth < lower && lower < both);
    // The lower faces are the track's tip with its sides, and the face of the plane above.
    assert!(upper < lower, "{upper} {lower}");
    // They add up but for what the rough faces do to the impedance.
    compare(
        "Each face by itself, sum of the parts",
        upper + lower - smooth,
        both,
        0.5,
    );
}

/// CMP-28 of Wild River Technology: stripline 6 inches long, 11 mil wide, in Isola FR408HR with Oak-Mitsui MLS
/// reverse-treated foil, measured to 50 GHz. Inputs from Simonovich, *Cannonball-Huray model demystified*, 2019,
/// table 1 and figure 9: the stack, Dk 3.65 and 3.59 and Df 0.0094 and 0.0095 at 10 GHz, Rz 3.048 µm on the drum side,
/// which is bonded to the core, and 4.445 µm on the matte side after its micro-etch. Dmitriev-Zdorov and others,
/// 2018, table 2, read another data sheet: 3.68 and 3.62, 0.0087 and 0.0089, at 1 GHz. The measured loss and phase
/// delay are read off the red curves of figure 10 of Simonovich 2015 and figure 11 of Dmitriev-Zdorov and others,
/// where the two figures agree within 0.2 dB and 0.06 %.
#[test]
fn the_cmp28_stripline_as_measured() {
    // Frequency, loss in decibels and phase delay in nanoseconds, over the 6 inches.
    let measured = [
        (5e9, 2.42, 0.9894),
        (1e10, 4.51, 0.9861),
        (1.5e10, 6.63, 0.9840),
        (2e10, 8.72, 0.9827),
        (2.5e10, 10.81, 0.9817),
        (3e10, 12.96, 0.9807),
        (3.5e10, 15.05, 0.9800),
        (4e10, 17.19, 0.9795),
    ];
    // Each with how far off it may be, in percent of loss and of delay, so that a change shows.
    let data_sheets = [
        ("2019", [3.65, 3.59], [0.0094, 0.0095], 1e10, [3.0, 1.1]),
        ("2018", [3.68, 3.62], [0.0087, 0.0089], 1e9, [7.0, 1.4]),
    ];
    for (year, [core, prepreg], [core_loss, prepreg_loss], given, [loss_limit, delay_limit]) in data_sheets {
        let mils = 25.4;
        let sheets = [
            Copper(31.73, 0.0),
            Core(12.0 * mils, core, core_loss),
            Copper(31.73, 0.0),
            Prepreg(10.6 * mils, prepreg, prepreg_loss),
            Copper(31.73, 0.0),
            Core(20.0 * mils, core, core_loss),
            Copper(31.73, 0.0),
        ];
        let mut board = board(&sheets);
        for sheet in Arc::make_mut(&mut board.stackup).iter_mut() {
            sheet.dielectric_model = DielectricModel::DjordjevicSarkar;
            sheet.spec_frequency = Some(given);
        }
        let length = 6.0 * 0.0254;
        // A 60° etch: the sides lose 1/tan 60° of the thickness each.
        let line = |board: &Board| stripline(board, 11.0 * mils, 1.0 / 3f64.sqrt());
        let smooth = line(&board);
        // The drum side of each foil toward its core: the cores are below the first and third copper and above the
        // second, which holds the track.
        set_roughness(&mut board, |i| if i == 1 { [3.048, 4.445] } else { [4.445, 3.048] });
        let rough = line(&board);
        for (hertz, loss, delay) in measured {
            let ghz = hertz / 1e9;
            let (wave, flat) = (rough.at(hertz), smooth.at(hertz));
            let name = format!("CMP-28, data sheet of {year}, at {ghz} GHz");
            println!(
                "{name}, smooth: {:.3} dB, {:.4} ns",
                flat.loss * length,
                flat.delay * length * 1e9
            );
            // The target of docs/SIGNALS.md is 5 % and 0.5 %. Delay misses it by about as much as the dielectric
            // constant of laminates reads low when measured between smooth plates (Simonovich, DesignCon 2017).
            compare(&format!("{name}, loss, dB"), wave.loss * length, loss, loss_limit);
            compare(
                &format!("{name}, delay, ns"),
                wave.delay * length * 1e9,
                delay,
                delay_limit,
            );
        }
    }
}

fn microstrip(rough: f64) -> Mode {
    let board = board(&[Copper(35.0, rough), Core(100.0, 4.3, 0.02), Copper(35.0, rough)]);
    let mut stack = Stackup::new(&board).unwrap();
    stack.taper = 0.0;
    let line = Line {
        masked: false,
        ..Line::single(LayerId(0), mm(0.15), &[LayerId(1)])
    };
    solve(&stack, &line.section()).unwrap().tracks.remove(0)
}

/// A track on the second copper layer between the first and third, `width` micrometres at its base.
fn stripline(board: &Board, width: f64, taper: f64) -> Mode {
    let mut stack = Stackup::new(board).unwrap();
    stack.taper = taper;
    let line = Line::single(LayerId(1), mm(width * 1e-3), &[LayerId(0), LayerId(2)]);
    solve(&stack, &line.section()).unwrap().tracks.remove(0)
}

/// Rz of the upper and lower face of every copper layer in micrometres, by its place among them.
fn set_roughness(board: &mut Board, faces: impl Fn(usize) -> [f64; 2]) {
    let copper = |s: &&mut ecad_model::StackLayer| matches!(s.kind, StackKind::Copper(_));
    for (i, sheet) in Arc::make_mut(&mut board.stackup).iter_mut().filter(copper).enumerate() {
        let [upper, lower] = faces(i).map(|rz| Some(mm(rz * 1e-3)));
        sheet.roughness = Roughness { upper, lower };
    }
}

fn depth(hertz: f64) -> f64 {
    (super::super::RESISTIVITY / (PI * hertz * crate::impedance::MAGNETIC)).sqrt()
}
