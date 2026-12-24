//! Heat that spreads in a plate and leaves from its faces.

use std::f64::consts::{PI, TAU};

use ecad_model::*;

use crate::small_boards::*;
use crate::{K, bessel, cooled, heat, heated, rise, say};

#[test]
fn evenly_heated_plate() {
    // Thick enough that the cooler edges do not matter.
    let mut b = board(2, 1000.0, 0.5);
    edge(&mut b, slab(0.0, 0.0, 100.0, 80.0));
    for l in [F, LayerId(1)] {
        copper(&mut b, A, l, vec![slab(0.0, 0.0, 100.0, 80.0)]);
    }
    let whole = smd("1", Point::mm(50.0, 40.0), PadShape::Rect, 100.0, 80.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![whole]));
    // The far face is a little cooler, by the laminate between.
    let far = 1.0 / (1.0 + 10.0 * 0.5e-3 / 0.29);
    let faces = 0.1 * 0.08 * (1.0 + far) + 0.36 * 2.5e-3 * (1.0 + far) / 2.0;
    let h = heat(&b, &heated(cooled(10.0), 4.0));
    assert!(say("plate, K", rise(&h, 30.0, 20.0), 4.0 / (10.0 * faces), h.error) < 2e-3);

    // Radiation alone, from black faces.
    let mut s = heated(cooled(0.0), 4.0);
    s.air.emissivity = 1.0;
    let h = heat(&b, &s);
    // The two faces and the laminate between them settle where all of the heat is shed.
    let glow = |t: f64| 5.670374e-8 * (t.powi(4) - 293.15f64.powi(4));
    let split = |lo: f64, hi: f64, high: &dyn Fn(f64) -> bool| {
        (0..60).fold((lo, hi), |(lo, hi), _| {
            let mid = (lo + hi) / 2.0;
            if high(mid) { (lo, mid) } else { (mid, hi) }
        })
    };
    let below = |top: f64| split(293.15, top, &|t| glow(t) > (top - t) * 0.29 / 0.5e-3).0;
    let sheds = |top: f64| (glow(top) + glow(below(top))) * (0.1 * 0.08 + 0.36 * 2.5e-3 / 2.0);
    let hot = split(293.15, 500.0, &|t| sheds(t) > 4.0).0;
    assert!(
        say(
            "plate that only radiates, K",
            rise(&h, 30.0, 20.0),
            hot - 293.15,
            h.error
        ) < 1e-3
    );
}

#[test]
fn small_heater_on_a_large_plate() {
    let mut b = board(1, 35.0, 0.2);
    edge(&mut b, slab(-150.0, -150.0, 150.0, 150.0));
    copper(&mut b, A, F, vec![slab(-150.0, -150.0, 150.0, 150.0)]);
    let disc = smd("1", Point::ZERO, PadShape::Circle, 4.0, 4.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![disc]));
    let h = heat(&b, &heated(cooled(10.0), 1.0));
    let sheet = K * 35e-6 + 0.81 * 0.235e-3;
    // The bare face is a little cooler, by the laminate between.
    let m = (10.0 * (1.0 + 1.0 / (1.0 + 10.0 * 0.2e-3 / 0.29)) / sheet).sqrt();
    let a = 2e-3;
    let middle = 1.0 / (PI * a * a * sheet * m * m) * (1.0 - m * a * bessel(m * a).1);
    assert!(say("point heater, middle, K", rise(&h, 0.0, 0.0), middle, h.error) < 5e-3);
    for r in [5.0, 20.0, 50.0] {
        let exact = 1.0 / (TAU * sheet) * 2.0 * bessel(m * a).2 / (m * a) * bessel(m * r * 1e-3).0;
        assert!(
            say(
                &format!("point heater at {r} mm, K"),
                rise(&h, r * 0.6, r * 0.8),
                exact,
                h.error
            ) < 5e-3
        );
    }
}

#[test]
fn heat_through_a_layered_stack() {
    let mut b = board(4, 35.0, 0.5);
    let whole = || slab(0.0, 0.0, 400.0, 400.0);
    edge(&mut b, whole());
    for l in 0..4 {
        copper(&mut b, A, LayerId(l), vec![whole()]);
    }
    let pad = smd("1", Point::mm(200.0, 200.0), PadShape::Rect, 400.0, 400.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(0.0), 100.0);
    s.air.film = Some([0.0, 50.0]);
    s.parts[0].junction_to_board = Some(0.2);
    let h = heat(&b, &s);
    let bottom = h.at(LayerId(3), Point::mm(200.0, 200.0)).unwrap() - 20.0;
    // Far from the edges, what crosses is what the bottom gives off there.
    let slabs = 50.0 * bottom * 1.5e-3 / 0.29;
    assert!(
        say(
            "stack, top to bottom, K",
            rise(&h, 200.0, 200.0) - bottom,
            slabs,
            h.error
        ) < 5e-3
    );
    let inside = h.parts[0].junction.unwrap() - h.parts[0].board;
    assert!(say("junction to board, K", inside, 20.0, h.error) < 1e-6);
}
