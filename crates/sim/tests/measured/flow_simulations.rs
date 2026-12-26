//! Air and board solved together by others, for copper planes that nobody has measured in the open.

use crate::*;

/// The current that warms a track of 35 µm by 20 K on average, for a track 2 mm and one 10 mm wide, across a
/// board of 100 × 160 × 1.6 mm (Adam, SEMI-THERM XX, 2004, table 2). His planes are given by their thickness and
/// their depth below the face.
#[test]
#[ignore = "slow"]
fn tracks_over_planes() {
    let mut t = Table::new("Adam, flow simulation");
    let (top, both) = (1.6, |depth: f64| vec![depth, 1.6 - depth]);
    for (name, um, depths, amps) in [
        ("no plane", 35.0, vec![], [4.0, 12.6]),
        ("35 µm on the back", 35.0, vec![top], [5.7, 18.7]),
        ("17 µm on the back", 17.0, vec![top], [5.5, 17.0]),
        ("17 µm at 0.25 mm", 17.0, both(0.25), [7.4, 21.0]),
        ("35 µm at 0.25 mm", 35.0, both(0.25), [8.4, 23.6]),
        ("17 µm at 0.5 mm", 17.0, both(0.5), [7.0, 20.2]),
        ("35 µm at 0.5 mm", 35.0, both(0.5), [7.2, 22.6]),
    ] {
        for (wide, amps) in [2.0, 10.0].into_iter().zip(amps) {
            t.row(&format!("{wide} mm, {name}"), rise(wide, amps, um, &depths), 20.0);
        }
    }
    t.finish();
}

fn rise(wide: f64, amps: f64, um: f64, depths: &[f64]) -> Rise {
    // Without a plane on the back, an empty layer closes the board.
    let mut layers: Vec<f64> = [0.0].iter().chain(depths).chain(&[1.6]).copied().collect();
    layers.dedup();
    let mut b = board(layers.len(), um, 1.6);
    gaps(&mut b, &layers.windows(2).map(|l| l[1] - l[0]).collect::<Vec<_>>());
    edge(&mut b, slab(0.0, 0.0, 100.0, 160.0));
    for i in 0..depths.len() {
        copper(&mut b, GND, LayerId(i as u8 + 1), vec![slab(0.0, 0.0, 100.0, 160.0)]);
    }
    track(&mut b, A, F, wide, Point::mm(0.0, 80.0), Point::mm(100.0, 80.0));
    let end = |n, x| smd(n, Point::mm(x, 80.0), PadShape::Rect, 0.5, wide, A, F);
    add(&mut b, part("X", Point::ZERO, vec![end("1", 0.25), end("2", 99.75)]));
    let mut s = Setup::default();
    // He does not say how the board stands. Our own solution of the air gives his 20 K upright, and 25 lying flat.
    s.air.board = Standing::Upright;
    s.air.ambient_c = 20.0;
    s.laminate = Laminate {
        through: 0.3,
        along: 0.3,
    };
    (s.copper.resistivity, s.copper.per_kelvin) = (1.75e-8, 0.00395);
    s.copper.thickness_um.insert("F.Cu".into(), 35.0);
    s.copper.outer = Some(OuterCopper::Finished);
    let (_, h) = run(&b, &driven(s.clone(), amps));
    mean_rise(&h, &s, F, [1.0, 99.0, 80.0])
}
