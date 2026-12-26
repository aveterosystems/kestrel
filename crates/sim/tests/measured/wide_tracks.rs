//! Wide tracks with strong currents on a board that hangs upright.

use crate::*;

/// Tracks of 5 and 10 mm across a board of 100 × 183 × 1.5 mm in a clear box, with thermocouples on their middle (Lese
/// and Scheuermann, Semikron, PCIM 2004, as printed in Components and Technologies 1/2010, pages 90 to 93). The top
/// copper was measured, 61 µm. The shapes are read off figure 3 to 0.3 mm and the temperatures off figure 5 to 2 °C, in
/// air of about 24.5 °C. The laminate and the copper below are not given.
///
/// Nor are the cables, so their size is **assumed**: the smallest that carries the 80 A the source went up to. IEC
/// 60204-1:2005, table 6, gives 70 A for 16 mm², 88 A for 25 mm² and 110 A for 35 mm² in free air (method E), with PVC
/// on copper in air of 40 °C. The rows hold 25 mm², and the sizes on either side are printed below them.
#[test]
#[ignore = "slow"]
fn tracks_for_strong_currents() {
    let mut t = Table::new("Semikron");
    for (name, wide, y, points) in [
        ("5 mm", 5.3, 95.15, &[(10.0, 33.0), (20.0, 62.0), (30.0, 117.0)][..]),
        (
            "10 mm",
            9.9,
            110.25,
            &[(20.0, 38.5), (30.0, 59.0), (40.0, 88.5), (50.0, 131.0)][..],
        ),
    ] {
        let mut b = board(2, 61.0, 1.5);
        edge(&mut b, slab(0.0, 0.0, 100.0, 183.0));
        for (layer, [x0, y0, x1, y1]) in OTHERS {
            copper(&mut b, NetId::NONE, layer, vec![slab(x0, y0, x1, y1)]);
        }
        for (at, mm) in [(95.15, 5.3), (110.25, 9.9)] {
            let net = if at == y { A } else { NetId::NONE };
            copper(&mut b, net, F, vec![slab(5.5, at - mm / 2.0, 93.0, at + mm / 2.0)]);
        }
        // The bolts of the cables.
        let bolt = |n, x| smd(n, Point::mm(x, y), PadShape::Circle, wide, wide, A, F);
        add(&mut b, part("X", Point::ZERO, vec![bolt("1", 11.1), bolt("2", 87.2)]));
        for &(amps, celsius) in points {
            let mut s = Setup::default();
            s.air.ambient_c = 24.5;
            s.copper.outer = Some(OuterCopper::Finished);
            s.air.board = Standing::Upright;
            let mut s = driven(s, amps);
            s.cables = vec![Cable {
                part: "X".into(),
                guessed: true,
                ..Default::default()
            }];
            let mut with = |mm2: f64| {
                s.cables[0].mm2 = mm2;
                let (_, h) = run(&b, &s);
                let there = h.at(F, Point::mm(49.0, y)).unwrap();
                rise_in(&h, &s, there - 24.5)
            };
            t.row(&format!("{name}, {amps} A"), with(25.0), celsius - 24.5);
            for mm2 in [16.0, 35.0] {
                let Rise { kelvin, within, .. } = with(mm2);
                println!("  with {mm2} mm²: {kelvin:.1} ± {within:.1} K");
            }
        }
    }
    t.finish();
}

/// The copper that carries nothing in these runs: the pads and the narrow parts of the other tracks.
const OTHERS: [(LayerId, [f64; 4]); 10] = [
    (F, [5.0, 30.1, 44.7, 59.9]),
    (F, [44.7, 40.2, 53.2, 50.0]),
    (F, [53.2, 30.1, 92.9, 59.9]),
    (F, [4.9, 130.8, 93.0, 136.0]),
    (B, [5.6, 5.2, 37.2, 35.0]),
    (B, [37.2, 14.7, 61.7, 24.8]),
    (B, [61.7, 5.2, 93.2, 35.0]),
    (B, [5.6, 55.0, 29.4, 84.7]),
    (B, [29.4, 64.9, 69.3, 74.8]),
    (B, [69.3, 55.0, 93.2, 84.7]),
];
