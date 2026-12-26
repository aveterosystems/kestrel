//! Tracks and two power resistors on one test board, seen by a thermal camera
//! (Ziegenfelder, master's thesis, Utah State University, 2022).
//!
//! The camera's readings are still inside the pictures of the thesis. The hottest of them on each track is used here,
//! as the number printed beside a picture is often that of a place next to it. The author measured the air before every
//! test and does not print it, but takes 22.5 °C off every reading in the charts, so that is what it was.

use crate::*;

const AIR: f64 = 22.5;

/// 4.1 × 7 inches, 1.6 mm, 2 oz copper on both sides. `net` gets X on its test points.
fn test_board(net: &str) -> Board {
    let mut b = board(2, 70.0, 1.46);
    edge(&mut b, slab(0.0, 0.0, 104.14, 177.8));
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/usu_board.txt");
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
            "track" => track(&mut b, own, side, v[0], Point::mm(v[1], v[2]), Point::mm(v[3], v[4])),
            "area" => copper(
                &mut b,
                own,
                side,
                vec![v.chunks(2).map(|p| Point::mm(p[0], p[1])).collect()],
            ),
            "via" => via(&mut b, own, Point::mm(v[0], v[1]), 1.27, 0.71),
            _ if own == A => {
                let p = |n, i: usize| smd(n, Point::mm(v[i], v[i + 1]), PadShape::Circle, 1.73, 1.73, A, side);
                add(&mut b, part("X", Point::ZERO, vec![p("1", 0), p("2", 2)]));
            }
            _ => {}
        }
    }
    b
}

#[test]
#[ignore = "slow"]
fn tracks_on_the_utah_board() {
    let mut t = Table::new("Utah State");
    // At 4 A the hottest place of two of the pictures is a screw.
    for (net, name, celsius) in [
        (
            "narrow",
            "50 mil",
            &[(4.0, 33.4), (6.0, 47.2), (8.0, 66.0), (10.0, 92.3)][..],
        ),
        ("wide", "100 mil", &[(6.0, 34.5), (8.0, 42.6), (10.0, 53.4)]),
        (
            "looped",
            "50 mil and back",
            &[(4.0, 37.7), (6.0, 50.6), (8.0, 72.1), (10.0, 102.5)],
        ),
        (
            "over-plane",
            "50 mil over copper",
            &[(6.0, 40.0), (8.0, 53.1), (10.0, 71.5)],
        ),
        (
            "through",
            "50 mil by six vias",
            &[(4.0, 35.0), (6.0, 46.7), (8.0, 68.3), (10.0, 96.1)],
        ),
    ] {
        let b = test_board(net);
        for &(amps, celsius) in celsius {
            let mut s = Setup::default();
            s.air.ambient_c = AIR;
            let (_, h) = run(&b, &driven(s.clone(), amps));
            let rise = rise_in(&h, &s, h.hottest[0].celsius - AIR);
            t.row(&format!("{name}, {amps} A"), rise, celsius - AIR);
        }
    }
    t.finish();
}

/// A power resistor of 1 Ω with its tab on a large pad. The camera sees its top. The thesis does not name the
/// package: the pads and the two tracks to it are those of a TO-263, so that is what it is taken as.
#[test]
#[ignore = "slow"]
fn resistors_on_the_utah_board() {
    let mut t = Table::new("Utah State");
    for (net, name, at, leads, celsius) in [
        (
            "tab-isolated",
            "resistor on one pad",
            (40.65, 104.66),
            96.57,
            [85.7, 145.0],
        ),
        (
            "tab-joined",
            "resistor on two pads",
            (60.96, 103.7),
            111.83,
            [69.5, 115.7],
        ),
    ] {
        let mut b = test_board(net);
        let tab = smd("2", Point::mm(at.0, at.1), PadShape::Rect, 10.16, 9.3, A, F);
        // The leads stand where the two tracks end in figure 4.1.
        let lead = |n, x| smd(n, Point::mm(x, leads), PadShape::Rect, 1.27, 1.27, NetId::NONE, F);
        let r = part(
            "R",
            Point::ZERO,
            vec![tab, lead("1", at.0 - 2.55), lead("3", at.0 + 2.52)],
        );
        // The body of TO-263, 10 × 9.2 mm, ends a millimetre short of its tab.
        let [far, near] = [-3.1, 6.1].map(|v: f64| at.1 + v * (leads - at.1).signum());
        let r = with_body(
            &b,
            r,
            "TO-263",
            slab(at.0 - 5.0, far.min(near), at.0 + 5.0, far.max(near)),
        );
        add(&mut b, r);
        for (amps, celsius) in [1.0f64, 1.5].into_iter().zip(celsius) {
            let (s, h) = warmed(&b, "R", amps * amps, |s| s.air.ambient_c = AIR);
            t.row(
                &format!("{name}, {amps} A"),
                rise_in(&h, &s, h.parts[0].top.unwrap() - AIR),
                celsius - AIR,
            );
        }
    }
    t.finish();
}
