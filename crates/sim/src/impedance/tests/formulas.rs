//! Published formulas, each inside the range its authors give, and the error they claim for it.
//!
//! The formulas for microstrip are ported from KiCad's `common/transline_calculations/microstrip.cpp`
//! and `coupled_microstrip.cpp`, without covers, thickness and losses.
//!
//! Copyright (C) 2001 Gopal Narayanan <gopal@astro.umass.edu>
//! Copyright (C) 2002 Claudio Girardi <claudio.girardi@ieee.org>
//! Copyright (C) 2005, 2006 Stefan Jahn <stefan@lkcc.org>
//! Copyright The KiCad Developers

use std::f64::consts::{FRAC_PI_4, PI, TAU};

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core};
use super::exact::{SPACE, elliptic_ratio};
use super::{compare, square_stack};
use crate::impedance::{Answer, Line, Stackup, solve};

const TOP: LayerId = LayerId(0);
const NEXT: LayerId = LayerId(1);
/// So thin that thickness moves nothing the formulas can see, in micrometres.
const FOIL: f64 = 0.2;

fn um(length: f64) -> i64 {
    mm(length * 1e-3)
}

fn bare(stack: &Stackup, line: Line) -> Answer {
    let line = Line { masked: false, ..line };
    solve(stack, &line.section()).unwrap()
}

/// Hammerstad and Jensen, 1980, for a strip `u` times as wide as it is high. They claim 0.2 % for
/// the dielectric constant and 0.01 % for the impedance in air.
fn hammerstad_jensen(u: f64, e: f64) -> (f64, f64) {
    let f = 6.0 + (TAU - 6.0) * (-(30.666 / u).powf(0.7528)).exp();
    let air = SPACE / TAU * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln();
    let a =
        1.0 + ((u.powi(4) + u * u / 2704.0) / (u.powi(4) + 0.432)).ln() / 49.0 + (1.0 + (u / 18.1).powi(3)).ln() / 18.7;
    let b = 0.564 * ((e - 0.9) / (e + 3.0)).powf(0.053);
    let constant = (e + 1.0) / 2.0 + (e - 1.0) / 2.0 * (1.0 + 10.0 / u).powf(-a * b);
    (air / constant.sqrt(), constant)
}

/// Kirschning and Jansen, 1984, for two strips `g` heights apart, without dispersion. They claim
/// 0.7 % for the dielectric constants and 0.6 % for the impedances. Even first, then odd.
fn kirschning_jansen(u: f64, g: f64, e: f64) -> [(f64, f64); 2] {
    let (single, constant) = hammerstad_jensen(u, e);
    let half = (e + 1.0) / 2.0;
    let even = hammerstad_jensen(u * (20.0 + g * g) / (10.0 + g * g) + g * (-g).exp(), e).1;
    let a = 0.7287 * (constant - half) * (1.0 - (-0.179 * u).exp());
    let b = 0.747 * e / (0.15 + e);
    let c = b - (b - 0.207) * (-0.414 * u).exp();
    let d = 0.593 + 0.694 * (-0.562 * u).exp();
    let odd = (half + a - constant) * (-c * g.powf(d)).exp() + constant;

    let q1 = 0.8695 * u.powf(0.194);
    let q2 = 1.0 + 0.7519 * g + 0.189 * g.powf(2.31);
    let q3 = 0.1975 + (16.6 + (8.4 / g).powi(6)).powf(-0.387) + (g.powi(10) / (1.0 + (g / 3.4).powi(10))).ln() / 241.0;
    let q4 = 2.0 * q1 / (q2 * ((-g).exp() * u.powf(q3) + (2.0 - (-g).exp()) * u.powf(-q3)));
    let q5 = 1.794 + 1.14 * (1.0 + 0.638 / (g + 0.517 * g.powf(2.43))).ln();
    let q6 = 0.2305 + (g.powi(10) / (1.0 + (g / 5.8).powi(10))).ln() / 281.3 + (1.0 + 0.598 * g.powf(1.154)).ln() / 5.1;
    let q7 = (10.0 + 190.0 * g * g) / (1.0 + 82.3 * g.powi(3));
    let q8 = (-6.5 - 0.95 * g.ln() - (g / 0.15).powi(5)).exp();
    let q9 = q7.ln() * (q8 + 1.0 / 16.5);
    let q10 = q4 - q5 / q2 * (u.ln() * q6 * u.powf(-q9)).exp();
    let impedance = |constant_here: f64, q: f64| {
        single * (constant / constant_here).sqrt() / (1.0 - constant.sqrt() * q * single / SPACE)
    };
    [(impedance(even, q4), even), (impedance(odd, q10), odd)]
}

#[test]
fn microstrip_of_no_thickness() {
    for e in [2.2, 4.3, 10.0] {
        let stack = square_stack(&[Copper(FOIL, 0.0), Core(1000.0, e, 0.0), Copper(35.0, 0.0)]);
        for u in [0.1, 0.5, 1.0, 2.0, 5.0] {
            let line = &bare(&stack, Line::single(TOP, um(1000.0 * u), &[NEXT])).tracks[0];
            let (impedance, constant) = hammerstad_jensen(u, e);
            let name = format!("Microstrip w/h {u}, constant {e}");
            compare(&format!("{name}, impedance"), line.impedance, impedance, 0.3);
            compare(&format!("{name}, effective"), line.permittivity, constant, 0.4);
        }
    }
}

#[test]
fn microstrip_pairs_of_no_thickness() {
    for e in [2.2, 4.3, 10.0] {
        let stack = square_stack(&[Copper(FOIL, 0.0), Core(1000.0, e, 0.0), Copper(35.0, 0.0)]);
        for (u, g) in [(0.2, 0.2), (0.5, 0.5), (1.0, 0.2), (1.0, 1.0), (2.0, 0.5), (3.0, 3.0)] {
            let line = Line::pair(TOP, um(1000.0 * u), um(1000.0 * g), &[NEXT]);
            let pair = bare(&stack, line).pair.unwrap();
            let [even, odd] = kirschning_jansen(u, g, e);
            let name = format!("Pair w/h {u}, gap {g}, constant {e}");
            compare(&format!("{name}, even"), pair.even(), even.0, 0.9);
            compare(&format!("{name}, odd"), pair.odd(), odd.0, 0.9);
            compare(
                &format!("{name}, even, effective"),
                pair.common.permittivity,
                even.1,
                1.2,
            );
            compare(
                &format!("{name}, odd, effective"),
                pair.differential.permittivity,
                odd.1,
                1.2,
            );
        }
    }
}

/// Kirschning and Jansen, 1982: the effective constant of a microstrip at a frequency times its
/// height, in GHz mm. They claim 0.6 % up to 60 GHz.
fn dispersed(u: f64, e: f64, still: f64, f: f64) -> f64 {
    let p1 = 0.27488 + u * (0.6315 + 0.525 / (1.0 + 0.0157 * f).powi(20)) - 0.065683 * (-8.7513 * u).exp();
    let p2 = 0.33622 * (1.0 - (-0.03442 * e).exp());
    let p3 = 0.0363 * (-4.6 * u).exp() * (1.0 - (-(f / 38.7).powf(4.97)).exp());
    let p4 = 1.0 + 2.751 * (1.0 - (-(e / 15.916).powi(8)).exp());
    e - (e - still) / (1.0 + p1 * p2 * ((p3 * p4 + 0.1844) * f).powf(1.5763))
}

#[test]
fn the_highest_frequency_is_where_delay_drifts() {
    for (e, height) in [(3.0, 100.0), (4.3, 200.0), (4.3, 1500.0), (10.0, 600.0)] {
        let stack = square_stack(&[Copper(18.0, 0.0), Core(height, e, 0.0), Copper(35.0, 0.0)]);
        for u in [0.5, 2.0] {
            let answer = bare(&stack, Line::single(TOP, um(height * u), &[NEXT]));
            let (line, end) = (&answer.tracks[0], answer.trust.hertz.end);
            let there = dispersed(u, e, line.permittivity, end * 1e-9 * height * 1e-3);
            let drift = (there / line.permittivity).sqrt() - 1.0;
            println!(
                "Constant {e}, height {height}, w/h {u}: {:.1} GHz, where delay is {:.2} % up",
                end * 1e-9,
                drift * 100.0
            );
            assert!((0.002..0.02).contains(&drift));
        }
    }
}

/// Wheeler, 1978, for a stripline with copper of some thickness. He claims 0.5 %.
fn wheeler(width: f64, height: f64, thick: f64, e: f64) -> f64 {
    let x = thick / height;
    let n = 2.0 / (1.0 + 2.0 / 3.0 * x / (1.0 - x));
    let side = (0.0796 * x / (width / height + 1.1 * x)).powf(n);
    let wider = x / (PI * (1.0 - x)) * (1.0 - 0.5 * ((x / (2.0 - x)).powi(2) + side).ln());
    let m = 8.0 / PI / (width / (height - thick) + wider);
    30.0 / e.sqrt() * (1.0 + m / 2.0 * (m + (m * m + 6.27).sqrt())).ln()
}

#[test]
fn stripline_with_thick_copper() {
    for thick in [18.0, 35.0, 70.0] {
        let stack = square_stack(&[
            Copper(35.0, 0.0),
            Core(200.0, 4.2, 0.0),
            Copper(thick, 0.0),
            Core(200.0, 4.2, 0.0),
            Copper(35.0, 0.0),
        ]);
        for width in [75.0, 150.0, 400.0] {
            let line = &bare(&stack, Line::single(NEXT, um(width), &[TOP, LayerId(2)])).tracks[0];
            let truth = wheeler(width, 400.0 + thick, thick, 4.2);
            compare(
                &format!("Stripline {width} µm, copper {thick} µm"),
                line.impedance,
                truth,
                0.8,
            );
        }
    }
}

#[test]
fn coplanar_line_on_a_slab() {
    // Conformal mapping by layers (Veyres and Fouad Hanna, 1980). It is exact for a slab without
    // end. On a thin slab it takes the open face for a wall, and misses by a percent or so.
    for (thickness, limit) in [(20_000.0, 0.2), (400.0, 1.5)] {
        let stack = square_stack(&[Copper(FOIL, 0.0), Core(thickness, 4.3, 0.0), Copper(35.0, 0.0)]);
        for (w, s) in [(400.0, 200.0), (600.0, 100.0)] {
            let line = Line {
                beside: Some(um(s)),
                ..Line::single(TOP, um(w), &[])
            };
            let line = &bare(&stack, line).tracks[0];
            let part = |x: f64| (FRAC_PI_4 * 2.0 * x / thickness).sinh();
            let (air, slab) = (
                elliptic_ratio(w / (w + 2.0 * s)),
                elliptic_ratio(part(w / 2.0) / part(w / 2.0 + s)),
            );
            let constant = 1.0 + 3.3 / 2.0 * slab / air;
            let name = format!("Coplanar {w}, gap {s}, slab {thickness} µm");
            compare(&format!("{name}, effective"), line.permittivity, constant, limit);
            compare(
                &format!("{name}, impedance"),
                line.impedance,
                SPACE / 4.0 / air / constant.sqrt(),
                limit,
            );
        }
    }
}

#[test]
fn wide_tracks_are_parallel_plates() {
    // The edges of two wide tracks are alike, so the difference is a plate without edges.
    let stack = square_stack(&[
        Copper(35.0, 0.0),
        Core(100.0, 4.6, 0.0),
        Core(50.0, 3.2, 0.0),
        Copper(35.0, 0.0),
    ]);
    let farads = |width: f64| bare(&stack, Line::single(TOP, um(width), &[NEXT])).capacitance[0][0];
    let truth = 8.854_187_8e-12 * 5e-3 / (100e-6 / 4.6 + 50e-6 / 3.2);
    compare(
        "Plates 5 mm wide, pF/m",
        (farads(15_000.0) - farads(10_000.0)) * 1e12,
        truth * 1e12,
        0.2,
    );
}

#[test]
fn broadside_pairs_mirror_in_the_middle() {
    // Driven against each other, the tracks see a plane half way between them.
    let sheets = |middle: Vec<super::Sheet>| {
        let mut all = vec![Copper(35.0, 0.0), Core(200.0, 4.2, 0.0), Copper(18.0, 0.0)];
        all.extend(middle);
        square_stack(&all)
    };
    let whole = sheets(vec![
        Core(150.0, 4.2, 0.0),
        Copper(18.0, 0.0),
        Core(200.0, 4.2, 0.0),
        Copper(35.0, 0.0),
    ]);
    let half = sheets(vec![Core(75.0, 4.2, 0.0), Copper(35.0, 0.0)]);
    let line = Line::single(NEXT, um(120.0), &[TOP, LayerId(3)]);
    let pair = Line {
        arrangement: super::super::Arrangement::Broadside { other: LayerId(2) },
        ..line
    };
    let pair = bare(&whole, pair).pair.unwrap();
    let mirrored = &bare(&half, Line::single(NEXT, um(120.0), &[TOP, LayerId(2)])).tracks[0];
    compare(
        "Broadside pair against its mirror",
        pair.odd(),
        mirrored.impedance,
        0.05,
    );
}

#[test]
fn the_ipc_formulas_are_only_rough() {
    // IPC-2141, inside its range of 0.1 < w/h < 2. It is known to miss by several percent.
    let stack = square_stack(&[Copper(35.0, 0.0), Core(200.0, 4.3, 0.0), Copper(35.0, 0.0)]);
    for width in [100.0, 200.0, 350.0] {
        let line = &bare(&stack, Line::single(TOP, um(width), &[NEXT])).tracks[0];
        let truth = 87.0 / (4.3f64 + 1.41).sqrt() * (5.98 * 200.0 / (0.8 * width + 35.0)).ln();
        compare(&format!("IPC-2141 microstrip {width} µm"), line.impedance, truth, 7.0);
    }
}
