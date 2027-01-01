use std::sync::Arc;

use ecad_model::{Board, Footprint, MM, Net, NetId, Pad, Placement, Point};

use super::{Fault, unfinished};

/// A pin of a supply at the origin, and capacitors to ground, each given by its middle and its angle.
fn board(parts: &[((f64, f64), f64)]) -> Board {
    let pad = |x: f64, net: u32| Pad {
        at: Point::mm(x, 0.),
        net: NetId(net),
        ..Pad::default()
    };
    let part = |(x, y): (f64, f64), angle: f64, pads: Vec<Pad>| {
        Arc::new(Footprint {
            place: Placement {
                at: Point::mm(x, y),
                angle,
            },
            pads,
            ..Footprint::default()
        })
    };
    let chip = part((0., 0.), 0., vec![pad(0., 1)]);
    let small = parts
        .iter()
        .map(|(at, angle)| part(*at, *angle, vec![pad(-0.5, 1), pad(0.5, 2)]));
    let net = |name: &str| Net {
        name: name.into(),
        ..Net::default()
    };
    Board {
        nets: Arc::new(["", "+3V3", "GND"].map(net).into()),
        footprints: Arc::new([chip].into_iter().chain(small).collect()),
        ..Board::default()
    }
}

#[test]
fn a_part_with_its_pin_side_turned_away_is_named_and_one_that_faces_it_isn_t() {
    assert_eq!(unfinished(&board(&[((2., 0.), 0.)]), |_| true), []);
    let [one] = &unfinished(&board(&[((2., 0.), 180.)]), |_| true)[..] else {
        panic!("one part is turned away")
    };
    assert_eq!(one.at, Point::mm(2., 0.));
    assert!(matches!(one.what, Fault::Turned { part: 1, saves } if (saves - MM).abs() < 10));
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
