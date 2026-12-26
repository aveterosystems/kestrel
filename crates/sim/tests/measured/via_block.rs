//! A block of vias under a transistor (Shen and others, IEEE TPEL, 2019).

use crate::*;

/// A block of vias under a transistor, against a flow simulation that was itself checked by test.
#[test]
#[ignore = "slow"]
fn block_of_thermal_vias() {
    let mut b = board(4, 70.0, 0.44);
    let whole = || slab(0.0, 0.0, 5.6, 5.6);
    edge(&mut b, whole());
    (0..4).for_each(|l| copper(&mut b, A, LayerId(l), vec![whole()]));
    for i in 0..144 {
        let at = |i: i32| 0.325 + 0.45 * i as f64;
        via(&mut b, A, Point::mm(at(i % 12), at(i / 12)), 0.4, 0.21);
    }
    let pad = smd("1", Point::mm(2.8, 2.8), PadShape::Rect, 5.6, 5.6, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = Setup::default();
    s.copper.outer = Some(OuterCopper::Finished);
    s.air.emissivity = 0.0;
    s.air.film = Some([0.0, 200.0]);
    s.parts = vec![PartHeat {
        part: "X".into(),
        watts: 1.0,
        ..Default::default()
    }];
    let r = Solver::new(&b)
        .solve(&s, Study::Heat, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    let h = r.heat.unwrap();
    // The edges cool as well here, evenly from top to bottom, which the study's do not.
    let through = h.out[1] + h.out[2] / 2.0;
    let bottom = 25.0 + h.out[1] / (200.0 * 5.6e-3 * 5.6e-3);
    let ours = (h.parts[0].board - bottom) / through;
    let mut t = Table::new("Shen, flow simulation");
    t.row("144 vias, top to bottom, 1 W", rise_in(&h, &s, ours), 1.86);
    t.finish();
}
