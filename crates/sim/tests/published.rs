//! Comparisons with measurements and studies that others have published. The sources, and what each
//! leaves unsaid, are in docs/SIMULATION.md. They take minutes, so they run with
//! `cargo test --release -p ecad-sim --test published -- --ignored --nocapture`.

mod small_boards;
use ecad_model::*;
use ecad_sim::*;
use small_boards::*;

const B: LayerId = LayerId(1);

fn say(name: &str, got: f64, published: f64) -> f64 {
    println!(
        "{name:44} {got:9.2} {published:9.2} {:+7.1} %",
        (got / published - 1.0) * 100.0
    );
    got / published - 1.0
}

/// A steady current from pad 1 to pad 2 of X.
fn driven(mut s: Setup, amps: f64) -> Setup {
    s.sources = vec![Supply {
        name: "S".into(),
        volts: 10.0,
        from: pins("X", "1", "A"),
        ..Default::default()
    }];
    s.loads = vec![Load {
        name: "L".into(),
        draws: Demand::Amps(amps),
        from: pins("X", "2", "A"),
        ..Default::default()
    }];
    s
}

fn run(b: &Board, s: &Setup) -> (Power, Heat) {
    let r = Solver::new(b)
        .solve(s, Study::Both, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    ((*r.power.unwrap()).clone(), (*r.heat.unwrap()).clone())
}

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
        hot: &[(2.0, 537.1, 55.4)],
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
    println!("{:44} {:>9} {:>9}", "", "here", "measured");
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
        // The real thickness was not measured. The cold resistance tells it, for the hot tests.
        let real = r.ohms * 1e3 / net.cold.0;
        for l in ["F.Cu", "B.Cu"] {
            s.copper.thickness_um.insert(l.into(), 35.0 * real);
        }
        s.copper.plating_um *= real;
        s.air.ambient_c = 23.0;
        for &(amps, mv, peak) in net.hot {
            let (p, h) = run(&b, &driven(s.clone(), amps));
            let off = say(&format!("{name} at {amps} A, mV"), (10.0 - p.loads[0].volts) * 1e3, mv);
            assert!(off.abs() < 0.08, "{name}");
            let rise = h.hottest[0].celsius - 23.0;
            let off = say(&format!("{name} at {amps} A, hottest rise, K"), rise, peak - 23.0);
            // The camera itself is good to 2 K.
            assert!(off.abs() < 0.1 || (rise - peak + 23.0).abs() < 3.0, "{name}");
        }
    }
}

/// Two tracks, each crossing the board by one via, with thermocouples on the track and on the via.
#[test]
#[ignore = "slow"]
fn track_and_via_temperatures() {
    let inch = 25.4;
    for (mils, across, amps, track_c, via_c) in [
        (27.0, 0.55, 4.75, 66.0, 64.5),
        (27.0, 0.55, 6.65, 114.0, 109.0),
        (200.0, 1.05, 4.75, 30.5, 31.5),
        (200.0, 1.05, 8.55, 40.5, 44.5),
    ] {
        let mut b = board(2, 52.5, 1.5);
        edge(&mut b, slab(0.0, 0.0, 7.9 * inch, 2.5 * inch));
        for (y, own, w) in [(0.55, across == 0.55, 27.0), (1.05, across == 1.05, 200.0)] {
            let net = if own { A } else { NetId::NONE };
            let at = |x: f64| Point::mm(x * inch, y * inch);
            track(&mut b, net, F, w / 1000.0 * inch, at(1.0), at(4.0));
            track(&mut b, net, B, w / 1000.0 * inch, at(4.0), at(7.0));
            via(&mut b, net, at(4.0), 0.6, 0.254);
            if own {
                let p = |n, x, l| smd(n, at(x), PadShape::Rect, 0.4 * inch, 0.25 * inch, A, l);
                add(&mut b, part("X", Point::ZERO, vec![p("1", 0.8, F), p("2", 7.2, B)]));
            }
        }
        let mut s = Setup::default();
        s.air.ambient_c = 22.0;
        s.copper.plating_um = 35.0;
        let (_, h) = run(&b, &driven(s, amps));
        let at = |x: f64| h.at(F, Point::mm(x * inch, across * inch)).unwrap();
        // The air was not measured, so only the step from track to via can be held to.
        let off = (at(4.0) - at(2.5)) - (via_c - track_c);
        assert!(off.abs() < 1.5 + 0.12 * (track_c - 22.0), "{mils} mil: {off} K");
        say(
            &format!("{mils} mil at {amps} A, track rise, K"),
            at(2.5) - 22.0,
            track_c - 22.0,
        );
        say(
            &format!("{mils} mil at {amps} A, via rise, K"),
            at(4.0) - 22.0,
            via_c - 22.0,
        );
    }
}

/// Tracks on the outside of a bare board, against the equation fitted to the charts of IPC-2152.
#[test]
#[ignore = "slow"]
fn ipc_2152_outer_tracks() {
    for (ounces, mils, aims) in [
        (2.0, 20.0, [10.0, 30.0, 60.0]),
        (2.0, 100.0, [10.0, 30.0, 60.0]),
        (3.0, 200.0, [10.0, 30.0, 60.0]),
    ] {
        let um = 35.0 * ounces;
        for rise in aims {
            // 215.3 · I² · W^-1.15 · Th^-1, in mils.
            let amps = (rise / 215.3 * f64::powf(mils, 1.15) * um / 25.4f64).sqrt();
            let mut b = board(1, um, 1.6);
            edge(&mut b, slab(0.0, 0.0, 350.0, 45.0));
            track(
                &mut b,
                A,
                F,
                mils * 0.0254,
                Point::mm(25.0, 22.5),
                Point::mm(325.0, 22.5),
            );
            let p = |n, x| smd(n, Point::mm(x, 22.5), PadShape::Rect, 5.0, 5.0, A, F);
            add(&mut b, part("X", Point::ZERO, vec![p("1", 25.0), p("2", 325.0)]));
            let mut s = Setup::default();
            s.air.ambient_c = 25.0;
            let (_, h) = run(&b, &driven(s, amps));
            let off = say(
                &format!("{mils} mil, {ounces} oz at {amps:.2} A, K"),
                h.at(F, Point::mm(175.0, 22.5)).unwrap() - 25.0,
                rise,
            );
            // Wide tracks read cool: the boards of the standard conduct less than usual FR4.
            assert!((-0.2..0.1).contains(&off), "{mils} mil");
        }
    }
}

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
    assert!(say("144 vias, top to bottom, K/W", ours, 1.86).abs() < 0.05);
}
