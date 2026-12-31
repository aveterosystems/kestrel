//! Lines on two layers, and a track between two others that is grounded or floating, against Cohn's closed form and
//! against finite elements in NGSolve (`crates/sim/tests/coupled_lines.py`).

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core, Prepreg};
use super::exact::elliptic_ratio;
use super::{compare, square_stack};
use crate::impedance::{Answer, Section, Stackup, Strip, solve, solve_on_grid, step_noise};

/// What `coupled_lines.py` prints on its finer mesh: capacitance and inductance matrices, row after row, per metre.
/// The coarser mesh is within 0.01 % of these.
const NGSOLVE: [(&str, &[f64], &[f64]); 7] = [
    (
        "broadside 0.1",
        &[8.032715e-11, -2.892211e-11, -2.892211e-11, 8.032699e-11],
        &[6.365856e-07, 2.292056e-07, 2.292056e-07, 6.365869e-07],
    ),
    (
        "broadside 0.3",
        &[1.371066e-10, -6.549173e-11, -6.549173e-11, 1.371066e-10],
        &[4.205695e-07, 2.008935e-07, 2.008935e-07, 4.205695e-07],
    ),
    (
        "broadside 1.0",
        &[3.237592e-10, -1.897480e-10, -1.897480e-10, 3.237591e-10],
        &[2.093886e-07, 1.227180e-07, 1.227180e-07, 2.093886e-07],
    ),
    (
        "offset",
        &[1.283432e-10, -1.594163e-11, -1.594163e-11, 1.283436e-10],
        &[3.835943e-07, 5.278384e-08, 5.278384e-08, 3.835933e-07],
    ),
    (
        "row",
        &[
            1.452075e-10,
            -2.318347e-11,
            -2.437339e-13,
            -2.318347e-11,
            1.502997e-10,
            -2.318420e-11,
            -2.437339e-13,
            -2.318420e-11,
            1.452093e-10,
        ],
        &[
            3.354516e-07,
            5.406538e-08,
            9.348249e-09,
            5.406538e-08,
            3.321504e-07,
            5.406629e-08,
            9.348249e-09,
            5.406629e-08,
            3.354482e-07,
        ],
    ),
    (
        "guarded",
        &[1.452075e-10, -2.437339e-13, -2.437339e-13, 1.452093e-10],
        &[3.266512e-07, 5.476724e-10, 5.476724e-10, 3.266475e-07],
    ),
    (
        "floating",
        &[1.416354e-10, -3.823541e-12, -3.823541e-12, 1.416365e-10],
        &[3.354432e-07, 9.356168e-09, 9.356168e-09, 3.354407e-07],
    ),
];

/// Copper of 0.2 µm, which is as near to none as the solver takes.
const THIN: f64 = 0.2;

fn um(length: f64) -> i64 {
    mm(length * 1e-3)
}

fn strip(layer: u8, left: f64, right: f64) -> Strip {
    Strip {
        layer: LayerId(layer),
        left: um(left),
        right: um(right),
    }
}

fn planes(first: u8, last: u8) -> Vec<Strip> {
    vec![Strip::plane(LayerId(first)), Strip::plane(LayerId(last))]
}

/// Broadside strips of `width` µm, 200 µm apart, centred between planes 1 mm apart in a dielectric constant of 4.
fn broadside(width: f64) -> (Stackup, Section) {
    let stack = square_stack(&[
        Copper(35.0, 0.0),
        Core(400.0 - THIN, 4.0, 0.0),
        Copper(THIN, 0.0),
        Prepreg(200.0, 4.0, 0.0),
        Copper(THIN, 0.0),
        Core(400.0 - THIN, 4.0, 0.0),
        Copper(35.0, 0.0),
    ]);
    let section = Section {
        tracks: vec![strip(2, -width / 2.0, width / 2.0), strip(1, -width / 2.0, width / 2.0)],
        returns: planes(0, 3),
        floating: vec![],
        masked: false,
    };
    (stack, section)
}

/// Even and odd impedance of Cohn's broadside strips, by "Characteristic Impedances of Broadside-Coupled Strip
/// Transmission Lines", IRE Trans. MTT 8, 1960, for strips `width` and `apart` over the way between the planes.
fn cohn(width: f64, apart: f64, permittivity: f64) -> (f64, f64) {
    let ratio = |k: f64| (k / apart - 1.0) / (1.0 / (k * apart) - 1.0);
    let wide = |k: f64| {
        let r = ratio(k).sqrt();
        (((1.0 + r) / (1.0 - r)).ln() - apart * ((1.0 + r / k) / (1.0 - r / k)).ln()) / std::f64::consts::PI
    };
    let (mut low, mut high) = (apart * (1.0 + 1e-12), 1.0 - 1e-15);
    for _ in 0..200 {
        let k = (low + high) / 2.0;
        if wide(k) < width { low = k } else { high = k }
    }
    let k = (low + high) / 2.0;
    let root = permittivity.sqrt();
    (188.3 / elliptic_ratio(k) / root, 296.1 * apart / k.atanh() / root)
}

fn even_odd(answer: &Answer) -> (f64, f64) {
    let (c, l) = (&answer.capacitance, &answer.inductance);
    let even = ((l[0][0] + l[0][1]) / (c[0][0] + c[0][1])).sqrt();
    let odd = ((l[0][0] - l[0][1]) / (c[0][0] - c[0][1])).sqrt();
    (even, odd)
}

/// Cohn says his formulas hold where the strips are at least 0.35 of the way from one to a plane, so 0.1 mm is left
/// out: there NGSolve and this solver agree, and Cohn's even mode is 1.6 % low.
#[test]
fn broadside_strips_by_cohn() {
    for width in [300.0, 1000.0] {
        let (stack, section) = broadside(width);
        let (even, odd) = even_odd(&solve(&stack, &section).unwrap());
        let (cohn_even, cohn_odd) = cohn(width / 1000.0, 0.2, 4.0);
        compare(
            &format!("Broadside {width} µm, even (Cohn 1960)"),
            even,
            cohn_even,
            0.15,
        );
        compare(&format!("Broadside {width} µm, odd (Cohn 1960)"), odd, cohn_odd, 0.25);
    }
}

fn against_ngsolve(name: &str, stack: &Stackup, section: &Section) {
    let (_, farads, henries) = NGSOLVE.iter().find(|n| n.0 == name).unwrap();
    let answer = solve(stack, section).unwrap();
    let size = section.tracks.len();
    for (k, (c, l)) in farads.iter().zip(*henries).enumerate() {
        let (i, j) = (k / size, k % size);
        // Far cells are a hundredth of the near ones, and are held to a hundredth of their own size more loosely.
        let loose = if c.abs() < 1e-11 { 3.0 } else { 0.5 };
        compare(
            &format!("{name}, C{}{} pF/m", i + 1, j + 1),
            answer.capacitance[i][j] * 1e12,
            c * 1e12,
            loose,
        );
        compare(
            &format!("{name}, L{}{} nH/m", i + 1, j + 1),
            answer.inductance[i][j] * 1e9,
            l * 1e9,
            loose,
        );
    }
}

#[test]
fn broadside_strips_by_ngsolve() {
    for width in [100.0, 300.0, 1000.0] {
        let (stack, section) = broadside(width);
        against_ngsolve(&format!("broadside {:.1}", width / 1000.0), &stack, &section);
    }
}

#[test]
fn offset_broadside_tracks_by_ngsolve() {
    let stack = square_stack(&[
        Copper(35.0, 0.0),
        Core(200.0, 4.6, 0.0),
        Copper(35.0, 0.0),
        Prepreg(150.0, 4.0, 0.0),
        Copper(35.0, 0.0),
        Core(200.0, 4.6, 0.0),
        Copper(35.0, 0.0),
    ]);
    let section = Section {
        tracks: vec![strip(2, 0.0, 150.0), strip(1, 350.0, 500.0)],
        returns: planes(0, 3),
        floating: vec![],
        masked: false,
    };
    against_ngsolve("offset", &stack, &section);
}

/// A stripline of two dielectrics with three tracks in a row. The middle one is a line, then grounded, then floating.
#[test]
fn a_track_between_two_others_by_ngsolve() {
    let stack = square_stack(&[
        Copper(35.0, 0.0),
        Prepreg(200.0, 4.0, 0.0),
        Copper(35.0, 0.0),
        Core(200.0, 4.6, 0.0),
        Copper(35.0, 0.0),
    ]);
    let [victim, middle, loud] = [0.0, 300.0, 600.0].map(|left| strip(1, left, left + 150.0));
    let section = |tracks: Vec<Strip>, returns: Vec<Strip>, floating: Vec<Strip>| Section {
        tracks,
        returns: [planes(0, 2), returns].concat(),
        floating,
        masked: false,
    };
    against_ngsolve("row", &stack, &section(vec![victim, middle, loud], vec![], vec![]));
    against_ngsolve("guarded", &stack, &section(vec![victim, loud], vec![middle], vec![]));
    against_ngsolve("floating", &stack, &section(vec![victim, loud], vec![], vec![middle]));
}

/// The crosstalk check solves its cuts on 0.4 of the usual grid. The noise of a step on the last track, over 5 cm
/// with a 50 ps edge, stays within a tenth of a per cent of the step of the same from NGSolve's matrices.
#[test]
fn crosstalk_on_a_coarser_grid() {
    let stripline = square_stack(&[
        Copper(35.0, 0.0),
        Prepreg(200.0, 4.0, 0.0),
        Copper(35.0, 0.0),
        Core(200.0, 4.6, 0.0),
        Copper(35.0, 0.0),
    ]);
    let [victim, middle, loud] = [0.0, 300.0, 600.0].map(|left| strip(1, left, left + 150.0));
    let row = |tracks: Vec<Strip>, returns: Vec<Strip>, floating: Vec<Strip>| Section {
        tracks,
        returns: [planes(0, 2), returns].concat(),
        floating,
        masked: false,
    };
    let (stack, section) = broadside(1000.0);
    let cases = [
        ("broadside 1.0", stack, section),
        (
            "row",
            stripline.clone(),
            row(vec![victim, middle, loud], vec![], vec![]),
        ),
        (
            "guarded",
            stripline.clone(),
            row(vec![victim, loud], vec![middle], vec![]),
        ),
        ("floating", stripline, row(vec![victim, loud], vec![], vec![middle])),
    ];
    for (name, stack, section) in cases {
        let (_, farads, henries) = NGSOLVE.iter().find(|n| n.0 == name).unwrap();
        let size = section.tracks.len();
        let square = |cells: &[f64]| cells.chunks(size).map(<[f64]>::to_vec).collect::<Vec<_>>();
        let noise = |c: &[Vec<f64>], l: &[Vec<f64>]| step_noise(c, l, size - 1, 0.05, 50e-12).unwrap();
        let theirs = noise(&square(farads), &square(henries));
        let answer = solve_on_grid(&stack, &section, 0.4).unwrap();
        let ours = noise(&answer.capacitance, &answer.inductance);
        // Measured: 0.073 % of the step at most, at the near end of the broadside pair, which couples 32 %.
        let near = (ours.near[0] - theirs.near[0]).abs();
        let far = (ours.far[0] - theirs.far[0]).abs();
        assert!(near < 1e-3 && far < 1e-3, "{name}: {ours:?} against {theirs:?}");
    }
}
