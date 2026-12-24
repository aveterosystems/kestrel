//! Where the current goes, and what it costs.

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{SQUARE, close, pair, solve};

#[test]
fn the_supply_and_its_return_both_drop() {
    let (b, s) = pair();
    let r = solve(&b, &s, Study::Power).unwrap();
    let p = r.power.unwrap();
    // Current leaves a perfect joint at its inner edge, so 40 squares each way.
    let copper = 2.0 * 40.0 * SQUARE;
    let drop = 1.0 - p.loads[0].volts;
    close(drop, 2.0 * (0.01 + copper), 0.002);
    close(p.sources[0].amps, 2.0, 1e-6);
    close(p.loss, 4.0 * copper, 0.002);
    close(p.layers.iter().map(|l| l.watts).sum::<f64>(), p.loss, 0.01);
    // 2 A through 1 mm of 35 µm.
    let map = p.maps.iter().find(|m| m.net == Some(A)).unwrap();
    close(map.at(Point::mm(20.0, 0.5)).unwrap().1, 2.0 / 0.035, 1e-3);
    // The corners say the same as the squares where the current is even.
    let middle = map
        .squares()
        .zip(map.densities())
        .filter(|(s, _)| (15e6..25e6).contains(&s.min[0]));
    let mut seen = 0;
    for (_, corners) in middle {
        corners.iter().for_each(|d| close(f64::from(*d), 2.0 / 0.035, 1e-3));
        seen += 1;
    }
    assert!(seen > 4);
    assert!(r.last && !r.assumptions.is_empty() && !r.left_out.is_empty());
}

#[test]
fn constant_power_draws_more_as_the_voltage_falls() {
    let (b, mut s) = pair();
    let ohms = {
        let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
        (1.0 - p.loads[0].volts) / 2.0
    };
    s.loads[0].draws = Demand::Watts(3.0);
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    // The higher root of v (1 - v) = P R.
    close(p.loads[0].volts, (1.0 + (1.0 - 12.0 * ohms).sqrt()) / 2.0, 1e-4);
    // More than a quarter of V²/R can never arrive.
    s.loads[0].draws = Demand::Watts(0.3 / ohms);
    assert!(crate::faults::complaint(&b, &s, Study::Power).contains("Chip asks for more power"));
}

#[test]
fn a_neck_counts_the_current_across_it() {
    let (mut b, mut s) = pair();
    // A second way round, half as wide, over the same length.
    for way in [
        slab(0.0, 0.9, 1.0, 3.0),
        slab(40.0, 0.9, 41.0, 3.0),
        slab(0.0, 2.5, 41.0, 3.0),
    ] {
        copper(&mut b, A, F, vec![way]);
    }
    let neck = |name: &str, y0, y1| Neck {
        name: name.into(),
        net: "A".into(),
        layer: "F.Cu".into(),
        ends: [Point::mm(20.3, y0), Point::mm(20.3, y1)],
    };
    s.necks = vec![
        neck("wide", -0.5, 1.5),
        neck("narrow", 2.0, 3.5),
        neck("both", -0.5, 3.5),
    ];
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(p.necks[0] + p.necks[1], 2.0, 1e-6);
    close(p.necks[2], 2.0, 1e-6);
    assert!(p.necks[0] > 2.0 * p.necks[1] && p.necks[1] > 0.4, "{:?}", p.necks);
}

#[test]
fn a_part_in_series_passes_current_on() {
    let (mut b, mut s) = pair();
    let two = NetId(3);
    // A bead from net A to net B, close to the chip, which now sits on B.
    copper(&mut b, two, F, vec![slab(50.0, 0.0, 60.0, 1.0)]);
    let pad = |n, x, net| smd(n, Point::mm(x, 0.5), PadShape::Rect, 0.5, 1.0, net, F);
    add(
        &mut b,
        part("L1", Point::ZERO, vec![pad("1", 40.75, A), pad("2", 50.25, two)]),
    );
    add(&mut b, part("U2", Point::ZERO, vec![pad("1", 59.75, two)]));
    s.sources.push(Supply {
        name: "Bead".into(),
        volts: 0.0,
        ohms: 0.05,
        from: pins("L1", "1", "A"),
        to: Some(pins("L1", "2", "B")),
        ..Default::default()
    });
    s.loads[0].from = pins("U2", "1", "B");
    let p = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(
        1.0 - p.loads[0].volts,
        2.0 * (0.06 + (40.0 * 2.0 + 9.0) * SQUARE),
        0.002,
    );
    close(p.sources[1].amps.abs(), 2.0, 1e-6);
}

#[test]
fn pins_share_by_resistance_or_evenly() {
    let (mut b, mut s) = pair();
    // The chip gets a second supply pad a long way further along.
    copper(&mut b, A, F, vec![slab(40.0, 0.0, 81.0, 1.0)]);
    let near = smd("1", Point::mm(40.75, 0.5), PadShape::Rect, 0.5, 1.0, A, F);
    let far = smd("1", Point::mm(80.75, 0.5), PadShape::Rect, 0.5, 1.0, A, F);
    add(&mut b, part("U3", Point::ZERO, vec![near, far]));
    s.loads[0].from = pins("U3", "1", "A");
    s.necks = vec![Neck {
        name: "far".into(),
        net: "A".into(),
        layer: "F.Cu".into(),
        ends: [Point::mm(60.3, -0.5), Point::mm(60.3, 1.5)],
    }];
    let even = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(even.necks[0], 1.0, 1e-6);
    s.loads[0].pin_ohms = Some(0.01);
    let shared = solve(&b, &s, Study::Power).unwrap().power.unwrap();
    close(shared.necks[0], 2.0 * 0.01 / (0.02 + 39.75 * SQUARE), 0.01);
}
