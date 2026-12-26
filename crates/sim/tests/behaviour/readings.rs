//! What a temperature measured on the board does to the others. The boards that were "measured" are worked out too, but
//! made of something else than the setup says.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{close, solve};

/// Two parts on one board: X with a heat of its own, and Y a little way off with less.
fn two_parts() -> (Board, Setup) {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(0.0, 0.0, 60.0, 40.0));
    copper(&mut b, A, F, vec![slab(5.0, 5.0, 55.0, 35.0)]);
    for (name, x) in [("X", 15.0), ("Y", 45.0)] {
        let pad = smd("1", Point::mm(x, 20.0), PadShape::Rect, 4.0, 4.0, A, F);
        add(&mut b, part(name, Point::ZERO, vec![pad]));
    }
    let heater = |part: &str, watts| PartHeat {
        part: part.into(),
        watts,
        ..Default::default()
    };
    let s = Setup {
        parts: vec![heater("X", 1.0), heater("Y", 0.4)],
        ..Default::default()
    };
    (b, s)
}

/// The same with thinner copper, a worse laminate and a duller mask, each within what is usual.
fn made_worse(s: &Setup) -> Setup {
    let mut s = s.clone();
    s.copper.thickness_um.insert("F.Cu".into(), 31.0);
    s.laminate.along *= 0.8;
    s.air.emissivity *= 0.92;
    s
}

fn hot(b: &Board, s: &Setup) -> Heat {
    (*solve(b, s, Study::Heat).unwrap().heat.unwrap()).clone()
}

/// Sums made on several threads differ in their last digits.
fn same_parts(a: &Heat, b: &Heat) {
    for (a, b) in a.parts.iter().zip(&b.parts) {
        close(a.board, b.board, 1e-6);
        close(a.within, b.within, 1e-6);
    }
}

fn board_at(part: &str, celsius: f64) -> Reading {
    Reading {
        of: Measured::Board(part.into()),
        celsius,
        against: None,
    }
}

#[test]
fn one_reading_brings_the_other_places_closer() {
    let (b, mut s) = two_parts();
    let (alone, real) = (hot(&b, &s), hot(&b, &made_worse(&s)));
    s.readings = vec![board_at("X", real.parts[0].board)];
    let told = hot(&b, &s);
    assert!(told.readings[0].used);
    // A surer answer is given a finer mesh, so the two differ a little.
    let expected = told.readings[0].expected.as_ref().unwrap();
    close(expected.celsius, alone.parts[0].board, 0.01);

    let off = |h: &Heat, of: fn(&Heat) -> f64| (of(h) - of(&real)).abs();
    for of in [|h: &Heat| h.parts[1].board, |h: &Heat| h.hottest[0].celsius] {
        assert!(
            off(&told, of) < 0.8 * off(&alone, of),
            "{} {}",
            off(&told, of),
            off(&alone, of)
        );
    }
    // Where it was measured, the answer is nearly what was read.
    assert!(off(&told, |h| h.parts[0].board) < 0.2 * off(&alone, |h| h.parts[0].board));
    // And every place is surer, with the real one inside its range.
    for (told, (alone, real)) in told.parts.iter().zip(alone.parts.iter().zip(&real.parts)) {
        assert!(told.within < alone.within, "{told:?} {alone:?}");
        assert!((told.hottest - real.hottest).abs() < told.within);
    }
    // Copper that spreads less heat leaves the far corner cooler, although the reading was too warm.
    let far = Point::mm(58.0, 38.0);
    let [told, alone, real] = [&told, &alone, &real].map(|h| h.at(F, far).unwrap());
    assert!(
        told < alone && (told - real).abs() < (alone - real).abs(),
        "{told} {alone} {real}"
    );
}

#[test]
fn a_reading_of_what_was_worked_out_moves_nothing() {
    let (b, mut s) = two_parts();
    let alone = hot(&b, &s);
    let at = Point::mm(30.0, 20.0);
    let of = Measured::Spot {
        layer: "F.Cu".into(),
        at,
    };
    let celsius = alone.at(F, at).unwrap();
    s.readings = vec![Reading {
        of,
        celsius,
        against: None,
    }];
    let told = hot(&b, &s);
    assert!(told.readings[0].used);
    for (told, alone) in told.parts.iter().zip(&alone.parts) {
        close(told.board, alone.board, 1e-6);
        assert!(told.within < alone.within);
    }
}

/// Measured once with little heat, then asked with twice as much and other air.
#[test]
fn a_reading_still_counts_when_the_power_changes() {
    let (b, mut s) = two_parts();
    s.readings = vec![board_at("X", hot(&b, &made_worse(&s)).parts[0].board)];
    s.readings[0].against = hot(&b, &s).readings[0].expected.clone();
    s.parts.iter_mut().for_each(|p| p.watts *= 2.0);
    s.air.ambient_c += 15.0;
    let told = hot(&b, &s);
    let readings = std::mem::take(&mut s.readings);
    let (alone, real) = (hot(&b, &s), hot(&b, &made_worse(&s)));
    // Much closer where it was measured, and closer elsewhere: part of what was off there may be the part's own.
    for (i, share) in [0.3, 1.0].into_iter().enumerate() {
        let [told, alone, real] = [&told, &alone, &real].map(|h| h.parts[i].board);
        assert!(
            (told - real).abs() < share * (alone - real).abs(),
            "{told} {alone} {real}"
        );
    }
    // Held against the board as it is now, the same figure is far too cool to be true.
    s.readings = readings;
    s.readings[0].against = None;
    let wrong = hot(&b, &s);
    assert!(!wrong.readings[0].used);
    same_parts(&wrong, &alone);
}

#[test]
fn a_reading_of_a_place_that_is_not_there_is_not_used() {
    let (b, mut s) = two_parts();
    let alone = hot(&b, &s);
    // X has no body, so nothing is worked out for its top.
    let spot = |layer: &str, x| Measured::Spot {
        layer: layer.into(),
        at: Point::mm(x, 20.0),
    };
    let places = [
        Measured::Board("Z".into()),
        Measured::Top("X".into()),
        Measured::Chip("X".into()),
        spot("In1.Cu", 30.0),
        spot("F.Cu", 300.0),
    ];
    s.readings = places
        .map(|of| Reading {
            of,
            celsius: 40.0,
            against: None,
        })
        .into();
    let told = hot(&b, &s);
    for r in &told.readings {
        assert_eq!(
            *r,
            ReadingResult {
                expected: None,
                used: false
            }
        );
    }
    same_parts(&told, &alone);
}

/// The heat of a chip goes through the board, so a warmer board is under a warmer chip.
#[test]
fn a_chip_stays_above_the_board_that_was_measured() {
    let (b, mut s) = two_parts();
    s.parts[0].junction_to_board = Some(15.0);
    let inside = |h: &Heat| h.parts[0].junction.unwrap() - h.parts[0].board;
    let alone = hot(&b, &s);
    s.readings = vec![board_at("X", alone.parts[0].board + 10.0)];
    let told = hot(&b, &s);
    assert!(told.parts[0].body_within < alone.parts[0].body_within);
    assert!(
        inside(&told) > 0.9 * inside(&alone),
        "{} {}",
        inside(&told),
        inside(&alone)
    );
}
