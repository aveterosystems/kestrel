//! Long tracks, copper areas and vias on one test board, seen by a thermal camera
//! (master's thesis, Chalmers, 2025).

use crate::*;

struct Net {
    name: &'static str,
    /// Milliohms and °C measured with 0.1 A.
    cold: (f64, f64),
    /// Amps, millivolts, and the hottest place seen by a thermal camera, °C.
    hot: &'static [(f64, f64, f64)],
}

const NETS: [Net; 7] = [
    Net {
        name: "DC1",
        cold: (244.0, 23.9),
        // The mean of five equal boards, which lie between 49.2 and 55.4 °C, and between 461 and 537 mV.
        hot: &[(2.0, 491.9, 51.6)],
    },
    Net {
        name: "DC2",
        cold: (155.0, 25.2),
        hot: &[(2.0, 339.5, 44.4)],
    },
    Net {
        name: "DC3",
        cold: (408.0, 25.7),
        hot: &[(2.0, 954.5, 77.5)],
    },
    Net {
        name: "DC4",
        cold: (204.0, 25.9),
        hot: &[(2.0, 439.8, 52.5)],
    },
    Net {
        name: "DC6",
        cold: (403.0, 24.2),
        hot: &[(2.0, 1032.9, 80.6)],
    },
    Net {
        name: "DC7",
        cold: (53.0, 26.2),
        hot: &[(2.0, 105.9, 31.6), (3.0, 163.6, 38.4)],
    },
    Net {
        name: "DC9",
        cold: (34.0, 23.4),
        hot: &[(2.0, 68.9, 29.7), (3.0, 105.0, 32.9)],
    },
];

/// How much thicker the copper is than ordered. It was not measured. A single cold resistance is only good to 4 %, for
/// the current was read to a milliampere, so this is the mean of all seven.
const THICKER: f64 = 1.058;

/// The test board of the thesis, with X on the test points of one net.
fn thesis_board(net: &str) -> Board {
    let mut b = board(2, 35.0, 1.6);
    edge(&mut b, slab(24.08, 2.85, 114.08, 94.85));
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/dc_ir_board.txt");
    for line in std::fs::read_to_string(file).unwrap().lines() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[0] == "#" {
            continue;
        }
        let side = if words[2] == "B" { B } else { F };
        let own = if words[1] == net { A } else { NetId::NONE };
        let from = if words[0] == "via" { 2 } else { 3 };
        let v: Vec<f64> = words[from..].iter().map(|w| w.parse().unwrap()).collect();
        match words[0] {
            "track" => {
                let points: Vec<Point> = v[1..].chunks(2).map(|p| Point::mm(p[0], p[1])).collect();
                points
                    .windows(2)
                    .for_each(|w| track(&mut b, own, side, v[0], w[0], w[1]));
            }
            "fill" => copper(&mut b, own, side, vec![slab(v[0], v[1], v[2], v[3])]),
            "via" => via(&mut b, own, Point::mm(v[0], v[1]), 0.65, 0.3),
            _ if own == A => {
                let p = |n, i: usize| smd(n, Point::mm(v[i], v[i + 1]), PadShape::Circle, 1.6, 1.6, A, side);
                add(&mut b, part("X", Point::ZERO, vec![p("1", 0), p("2", 2)]));
            }
            _ => {}
        }
    }
    b
}

/// Voltage drop and heating of long tracks, copper areas and vias, measured on one board.
#[test]
#[ignore = "slow"]
fn drop_and_heat_on_a_measured_board() {
    let mut t = Table::new("Chalmers");
    for net in &NETS {
        let b = thesis_board(net.name);
        let mut s = Setup::default();
        s.copper.plating_um = 18.0;
        s.air.ambient_c = net.cold.1;
        let spot = |pad| Spot::Pins(pins("X", pad, "A"));
        let r = Solver::new(&b)
            .resistance(&s, &spot("1"), &spot("2"), &Aim::default(), &Control::default())
            .unwrap();
        let name = net.name;
        let off = say(&format!("{name} cold, mΩ"), r.ohms * 1e3, net.cold.0);
        // Makers allow themselves a tenth or more on the copper.
        assert!(off.abs() < 0.12, "{name}");
        for l in ["F.Cu", "B.Cu"] {
            s.copper.thickness_um.insert(l.into(), 35.0 * THICKER);
        }
        s.copper.plating_um *= THICKER;
        s.air.ambient_c = 23.0;
        for &(amps, mv, peak) in net.hot {
            let (p, h) = run(&b, &driven(s.clone(), amps));
            let off = say(&format!("{name} at {amps} A, mV"), (10.0 - p.loads[0].volts) * 1e3, mv);
            assert!(off.abs() < 0.08, "{name}");
            let rise = h.hottest[0].celsius - 23.0;
            t.row(&format!("{name}, {amps} A"), rise_in(&h, &s, rise), peak - 23.0);
        }
    }
    t.finish();
}

fn say(name: &str, got: f64, measured: f64) -> f64 {
    let off = got / measured - 1.0;
    println!("{name}: {got:.1}, measured {measured:.1}, {:+.1} %", off * 100.0);
    off
}
