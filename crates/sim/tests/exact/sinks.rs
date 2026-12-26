//! Heat from the top of a part into a heatsink.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{cooled, heat, heated, say};

/// A part of 10 x 10 mm in the middle of a board of 40 x 40.
fn board_with_part() -> Board {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(0.0, 0.0, 40.0, 40.0));
    let pad = smd("1", Point::mm(20.0, 20.0), PadShape::Rect, 0.5, 0.5, A, F);
    let x = part("X", Point::ZERO, vec![pad]);
    let x = with_body(&b, x, "Made up", slab(15.0, 15.0, 25.0, 25.0));
    add(&mut b, x);
    b
}

fn rated(to_air: f64, pad: Option<f64>) -> Heatsink {
    Heatsink {
        part: "X".into(),
        pad,
        kind: SinkKind::Rated(RatedSink { to_air, at_rise: None }),
    }
}

/// With nearly no other way out, all heat takes the pad and the sink: K/W times watts, one after the other. The chip is
/// on top of that by its figure to the top.
#[test]
fn heat_through_a_sink_of_known_resistance() {
    let mut s = heated(cooled(1e-6), 2.0);
    s.heatsinks.push(rated(10.0, Some(3.0)));
    let h = heat(&board_with_part(), &s);
    let sink = h.sinks[0].found.unwrap();
    assert!(say("sink of 10 K/W, K", sink.celsius - 20.0, 20.0, h.error) < 1e-3);
    assert!(say("watts into it", sink.watts, 2.0, h.error) < 1e-3);
    // 3 K·cm²/W over 1 cm².
    let top = h.parts[0].top.unwrap() - 20.0;
    assert!(say("part under its pad, K", top, 26.0, h.error) < 1e-3);
}

/// What is not described in full does not count, and what stands on nothing neither.
#[test]
fn a_sink_that_does_not_count_changes_nothing() {
    let b = board_with_part();
    let mut s = heated(crate::setup(), 1.0);
    let before = heat(&b, &s).parts[0].clone();
    s.heatsinks = vec![
        rated(10.0, None),
        Heatsink {
            part: "Y".into(),
            ..rated(10.0, Some(1.0))
        },
    ];
    let h = heat(&b, &s);
    assert_eq!(h.parts[0], before);
    let why: Vec<_> = h.sinks.iter().map(|s| s.found.unwrap_err()).collect();
    assert_eq!(why, [NoSink::Unfinished, NoSink::NoBody]);
}

/// All watts are found again, and the part is cooler the larger the sink. One that covers the board is also joined to it.
#[test]
fn a_finned_sink_cools_its_part() {
    let b = board_with_part();
    let with = |side: f64, fins: u32| {
        let mut s = heated(crate::setup(), 2.0);
        let plates = PlateFins {
            length: side,
            width: side,
            height: 15.0,
            base: 3.0,
            fins,
            fin_thickness: 1.0,
            emissivity: PlateFins::BLACK,
            ..PlateFins::default()
        };
        s.heatsinks.extend((side > 0.0).then_some(Heatsink {
            part: "X".into(),
            pad: Some(1.0),
            kind: SinkKind::Plates(plates),
        }));
        let h = heat(&b, &s);
        assert!((h.out.iter().sum::<f64>() - 2.0).abs() < 2e-5, "{:?}", h.out);
        assert!(side == 0.0 || (h.out[5] - h.sinks[0].found.unwrap().watts).abs() < 1e-9);
        h.parts[0].top.unwrap()
    };
    let (none, small, large) = (with(0.0, 0), with(10.0, 3), with(35.0, 6));
    println!("part without a sink {none:.1} °C, with 10 mm {small:.1}, with 35 mm {large:.1}");
    assert!(none > small + 5.0 && small > large + 5.0);
}
