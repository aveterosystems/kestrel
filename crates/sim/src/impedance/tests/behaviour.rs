//! What an answer has to do whatever the figures: settle on the grid, point the right way, and
//! refuse what makes no sense.

use ecad_model::{LayerId, mm};

use super::Sheet::{Copper, Core, Mask, Prepreg};
use super::{board, compare};
use crate::impedance::answer::{answer, on_grid};
use crate::impedance::shape::shape;
use crate::impedance::{Arrangement, Line, Section, Stackup, Strip, solve};

const TOP: LayerId = LayerId(0);
const SECOND: LayerId = LayerId(1);
const THIRD: LayerId = LayerId(2);
const BOTTOM: LayerId = LayerId(3);

/// The usual board with four layers, 1.6 mm thick.
pub(super) fn four_layers() -> Stackup {
    Stackup::new(&board(&[
        Mask(10.0, 3.3),
        Copper(35.0, 1.0),
        Prepreg(100.0, 4.1, 0.02),
        Copper(18.0, 1.0),
        Core(1200.0, 4.5, 0.018),
        Copper(18.0, 1.0),
        Prepreg(100.0, 4.1, 0.02),
        Copper(35.0, 1.0),
        Mask(10.0, 3.3),
    ]))
    .unwrap()
}

fn um(length: f64) -> i64 {
    mm(length * 1e-3)
}

pub(super) fn usual_lines() -> Vec<(&'static str, Line)> {
    let beside = |line: Line| Line {
        beside: Some(um(200.0)),
        ..line
    };
    let row = Line {
        arrangement: Arrangement::Row {
            tracks: 3,
            gap: um(150.0),
        },
        ..Line::single(TOP, um(150.0), &[SECOND])
    };
    let broadside = Line {
        arrangement: Arrangement::Broadside { other: THIRD },
        ..Line::single(SECOND, um(300.0), &[TOP, BOTTOM])
    };
    vec![
        ("Microstrip", Line::single(TOP, um(180.0), &[SECOND])),
        (
            "Bare microstrip",
            Line {
                masked: false,
                ..Line::single(TOP, um(180.0), &[SECOND])
            },
        ),
        ("Pair", Line::pair(TOP, um(120.0), um(100.0), &[SECOND])),
        ("Tight pair", Line::pair(TOP, um(75.0), um(50.0), &[SECOND])),
        ("Stripline off centre", Line::single(SECOND, um(100.0), &[TOP, THIRD])),
        ("Stripline pair", Line::pair(SECOND, um(90.0), um(120.0), &[TOP, THIRD])),
        ("Coplanar over a plane", beside(Line::single(TOP, um(170.0), &[SECOND]))),
        ("Coplanar without a plane", beside(Line::single(TOP, um(800.0), &[]))),
        (
            "Coplanar pair",
            beside(Line::pair(TOP, um(120.0), um(100.0), &[SECOND])),
        ),
        ("Broadside pair", broadside),
        ("Row of three", row),
    ]
}

#[test]
fn a_finer_grid_changes_little() {
    let stack = four_layers();
    for (name, line) in usual_lines() {
        let shape = shape(&stack, &line.section()).unwrap();
        let [usual, fine] = [1.0, 2.0].map(|fineness| {
            let (field, matrices) = on_grid(&shape, fineness).unwrap();
            answer(&shape, &field, &matrices)
        });
        let given = solve(&stack, &line.section()).unwrap().trust;
        println!(
            "{name}: grid error given as {:.3} %, good from {:.2e} to {:.2e} Hz",
            given.grid_error * 100.0,
            given.hertz.start,
            given.hertz.end
        );
        let (usual, fine) = (usual.main(), fine.main());
        compare(&format!("{name}, impedance"), usual.impedance, fine.impedance, 0.15);
        compare(
            &format!("{name}, effective"),
            usual.permittivity,
            fine.permittivity,
            0.2,
        );
        compare(
            &format!("{name}, copper loss"),
            usual.at(1e9).copper_loss,
            fine.at(1e9).copper_loss,
            0.5,
        );
        compare(
            &format!("{name}, dielectric loss"),
            usual.at(1e9).dielectric_loss,
            fine.at(1e9).dielectric_loss,
            0.8,
        );
        assert!(
            (usual.impedance / fine.impedance - 1.0).abs() <= given.grid_error,
            "{name}"
        );
        assert!(given.grid_error < 0.01, "{name}");
    }
}

#[test]
fn the_bottom_mirrors_the_top() {
    let stack = four_layers();
    let get = |layer, plane| {
        let answer = solve(&stack, &Line::pair(layer, um(120.0), um(100.0), &[plane]).section()).unwrap();
        answer.main().impedance
    };
    compare("Bottom pair against top", get(BOTTOM, THIRD), get(TOP, SECOND), 1e-6);
    let inner = |layer| {
        let answer = solve(&stack, &Line::single(layer, um(100.0), &[TOP, BOTTOM]).section()).unwrap();
        answer.main().impedance
    };
    compare("Lower inner track against upper", inner(THIRD), inner(SECOND), 1e-6);
}

#[test]
fn mask_and_ground_beside_lower_the_impedance() {
    // Simonovich gives 0.6 % for 25 µm of mask on a line of 50 ohms, 1.4 mm high.
    let stack = Stackup::new(&board(&[
        Mask(25.4, 3.3),
        Copper(35.6, 0.0),
        Core(1427.0, 4.39, 0.02),
        Copper(35.6, 0.0),
    ]))
    .unwrap();
    let get = |masked, beside| {
        let line = Line {
            masked,
            beside,
            ..Line::single(TOP, um(2700.0), &[SECOND])
        };
        solve(&stack, &line.section()).unwrap().main().clone()
    };
    let (bare, masked, ground) = (get(false, None), get(true, None), get(true, Some(um(300.0))));
    println!(
        "Bare {:.2}, masked {:.2}, with ground beside {:.2} ohms",
        bare.impedance, masked.impedance, ground.impedance
    );
    assert!((0.003..0.012).contains(&(1.0 - masked.impedance / bare.impedance)));
    assert!(ground.impedance < 0.97 * masked.impedance);
}

#[test]
fn crosstalk_points_the_right_way() {
    let stack = four_layers();
    let row = |layer, planes: &[LayerId], gap: f64| {
        let line = Line {
            arrangement: Arrangement::Row {
                tracks: 3,
                gap: um(gap),
            },
            ..Line::single(layer, um(150.0), planes)
        };
        solve(&stack, &line.section()).unwrap()
    };
    let near = row(TOP, &[SECOND], 150.0);
    let beside = near.crosstalk(0, 1).unwrap();
    let further = near.crosstalk(0, 2).unwrap();
    println!("Microstrip: {beside:?}, past one: {further:?}");
    // The field in air makes the magnetic side win, so the far end of a microstrip goes negative.
    assert!(beside.near > 0.0 && beside.far < 0.0);
    assert!(further.near < beside.near);
    assert!(row(TOP, &[SECOND], 300.0).crosstalk(0, 1).unwrap().near < beside.near / 2.0);
    assert_eq!(near.crosstalk(1, 1), None);
    assert_eq!(near.crosstalk(0, 3), None);

    // In a uniform filling both sides match, and nothing reaches the far end.
    let even = Stackup::new(&board(&[
        Copper(35.0, 0.0),
        Core(200.0, 4.2, 0.0),
        Copper(18.0, 0.0),
        Core(200.0, 4.2, 0.0),
        Copper(35.0, 0.0),
    ]))
    .unwrap();
    let line = Line::pair(SECOND, um(150.0), um(150.0), &[TOP, THIRD]);
    let inner = solve(&even, &line.section()).unwrap().crosstalk(0, 1).unwrap();
    println!("Stripline: {inner:?}");
    assert!(inner.near > 0.0 && inner.far.abs() < 0.01 * beside.far.abs());
}

#[test]
fn unreal_sections_are_refused() {
    let stack = four_layers();
    let strip = |layer, left: f64, right: f64| Strip {
        layer,
        left: um(left),
        right: um(right),
    };
    let ask = |tracks: Vec<Strip>, returns: Vec<Strip>| {
        let section = Section {
            tracks,
            returns,
            floating: vec![],
            masked: true,
        };
        solve(&stack, &section).unwrap_err().text
    };
    let track = strip(TOP, 0.0, 100.0);
    let plane = Strip::plane(SECOND);
    assert!(ask(vec![], vec![plane]).contains("No track"));
    assert!(ask(vec![track], vec![]).contains("no return path"));
    assert!(ask(vec![strip(TOP, 5.0, 5.0)], vec![plane]).contains("greater than 0"));
    assert!(ask(vec![track], vec![plane, strip(TOP, 90.0, 200.0)]).contains("overlaps"));
    assert!(ask(vec![track, strip(THIRD, 0.0, 100.0)], vec![plane]).contains("between"));
    assert!(ask(vec![strip(LayerId(9), 0.0, 1.0)], vec![plane]).contains("isn't in the stackup"));
}

#[test]
fn a_stackup_says_what_it_lacks() {
    let none = Stackup::new(&ecad_model::Board::default()).unwrap_err();
    assert!(none[0].text.contains("No physical stackup"));
    let bad = board(&[Copper(0.0, 0.0), Core(100.0, 0.5, 0.0), Copper(35.0, 0.0)]);
    assert_eq!(Stackup::new(&bad).unwrap_err().len(), 2);
}
