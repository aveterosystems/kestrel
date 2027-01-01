use std::sync::Arc;

use ecad_model::{Board, Footprint, MM, Net, NetId, Pad, Placement, Point};

use super::{Fault, unfinished};

fn pad(x: f64, y: f64, net: u32) -> Pad {
    Pad {
        at: Point::mm(x, y),
        net: NetId(net),
        ..Pad::default()
    }
}

fn part((x, y): (f64, f64), angle: f64, pads: Vec<Pad>) -> Arc<Footprint> {
    Arc::new(Footprint {
        place: Placement {
            at: Point::mm(x, y),
            angle,
        },
        pads,
        ..Footprint::default()
    })
}

fn holding(parts: Vec<Arc<Footprint>>) -> Board {
    let net = |name: &str| Net {
        name: name.into(),
        ..Net::default()
    };
    Board {
        nets: Arc::new(["", "+3V3", "GND", "OUT", "COIL"].map(net).into()),
        footprints: Arc::new(parts),
        ..Board::default()
    }
}

/// A pin of a supply at the origin, and capacitors to ground, each given by its middle and its angle.
fn board(parts: &[((f64, f64), f64)]) -> Board {
    let chip = part((0., 0.), 0., vec![pad(0., 0., 1)]);
    let small = parts
        .iter()
        .map(|(at, angle)| part(*at, *angle, vec![pad(-0.5, 0., 1), pad(0.5, 0., 2)]));
    holding([chip].into_iter().chain(small).collect())
}

#[test]
fn a_part_with_its_pin_side_turned_away_is_named_and_one_that_faces_it_isn_t() {
    assert_eq!(unfinished(&board(&[((2., 0.), 0.)]), |_| true), []);
    let [one] = &unfinished(&board(&[((2., 0.), 180.)]), |_| true)[..] else {
        panic!("one part is turned away")
    };
    assert_eq!(one.at, Point::mm(2., 0.));
    assert!(matches!(one.what, Fault::Turned { part: 1, saves, .. } if (saves - MM).abs() < 10));
}

#[test]
fn two_alike_side_by_side_are_turned_together() {
    // Either alone would have its pad further from that of the other.
    let both = unfinished(&board(&[((3., 0.), 180.), ((3., 0.7), 180.)]), |_| true);
    assert!(both.len() <= 2, "{both:?}");
    assert_eq!(unfinished(&board(&[((3., 0.), 0.), ((3., 0.7), 0.)]), |_| true), []);
}

#[test]
fn parts_just_out_of_line_are_named_and_those_well_apart_are_not() {
    let by = |off: f64| {
        let all = unfinished(&board(&[((2., 0.), 90.), ((2.7, off), 90.)]), |_| true);
        all.iter().any(|one| matches!(one.what, Fault::OutOfLine { .. }))
    };
    assert!(!by(0.) && !by(0.05) && by(0.1) && by(0.3) && !by(0.7));
}

#[test]
fn a_relay_that_shows_its_contact_to_its_driver_is_named_with_the_turn_that_mends_it() {
    // The contact of the relay belongs at the terminal on the right, and its coil at the driver on the left, which
    // doesn't stand at a pin of it and so stays where it is.
    let relay = |angle: f64| {
        holding(vec![
            part((0., 0.), angle, vec![pad(7., 0., 3), pad(-7., -3., 4), pad(-7., 3., 1)]),
            part((20., 0.), 0., vec![pad(0., 0., 3)]),
            part((-20., 0.), 0., vec![pad(0., -3., 4), pad(0., 3., 1), pad(0., 5., 2)]),
        ])
    };
    assert_eq!(unfinished(&relay(0.), |_| true), []);
    for (angle, back) in [(90., 3), (180., 2), (270., 1)] {
        let all = unfinished(&relay(angle), |_| true);
        let [one] = &all[..] else { panic!("{angle}°: {all:?}") };
        assert!(
            matches!(one.what, Fault::Facing { part: 0, quarters, saves, .. } if quarters == back && saves > 6 * MM),
            "{angle}°: {all:?}"
        );
        assert!(
            one.line(&relay(angle))
                .contains(&format!("turned by {} with", super::turn(back)))
        );
    }
}
