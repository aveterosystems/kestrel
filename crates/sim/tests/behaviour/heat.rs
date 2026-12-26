//! Where the heat goes.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{close, solve};

/// A via that only passes through a plane must not hand it any heat, nor current.
#[test]
fn a_via_passes_a_plane_it_does_not_touch() {
    let run = |touches: bool| {
        let mut b = board(3, 35.0, 0.5);
        edge(&mut b, slab(0.0, 0.0, 30.0, 30.0));
        copper(&mut b, A, F, vec![slab(5.0, 5.0, 25.0, 25.0)]);
        copper(&mut b, A, LayerId(2), vec![slab(14.0, 14.0, 16.0, 16.0)]);
        let mut plane = vec![slab(0.0, 0.0, 30.0, 30.0)];
        if !touches {
            plane.push(round(15.0, 15.0, 0.5, 64));
        }
        copper(&mut b, GND, LayerId(1), plane);
        via(&mut b, A, Point::mm(15.0, 15.0), 0.6, 0.3);
        add(
            &mut b,
            part(
                "X",
                Point::ZERO,
                vec![smd("1", Point::mm(15.0, 15.0), PadShape::Rect, 2.0, 2.0, A, F)],
            ),
        );
        let heater = PartHeat {
            part: "X".into(),
            watts: 1.0,
            ..Default::default()
        };
        let s = Setup {
            parts: vec![heater],
            ..Default::default()
        };
        solve(&b, &s, Study::Heat).unwrap().heat.unwrap().parts[0].board
    };
    let (through, joined) = (run(false), run(true));
    assert!(through > joined + 0.5, "{through} {joined}");
}

/// Without currents the copper makes no heat, and that is not minus nothing. The hottest spot is under the part, so
/// both answers say as much about how sure they are.
#[test]
fn a_warm_part_and_the_hottest_place_agree() {
    let mut b = board(2, 35.0, 1.5);
    edge(&mut b, slab(0.0, 0.0, 30.0, 30.0));
    copper(&mut b, A, F, vec![slab(5.0, 5.0, 25.0, 25.0)]);
    let pad = smd("1", Point::mm(8.0, 8.0), PadShape::Rect, 4.0, 4.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let s = Setup {
        parts: vec![PartHeat {
            part: "X".into(),
            watts: 1.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let h = solve(&b, &s, Study::Heat).unwrap().heat.unwrap();
    assert!(h.from_copper == 0.0 && h.from_copper.is_sign_positive());
    let (x, hot) = (&h.parts[0], &h.hottest[0]);
    close(x.hottest, hot.celsius, 0.01);
    close(x.within, hot.within, 0.03);
}
