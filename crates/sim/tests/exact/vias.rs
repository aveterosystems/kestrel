//! Heat that goes through a board by its vias.

use std::f64::consts::{PI, TAU};

use ecad_model::*;

use crate::small_boards::*;
use crate::{K, bessel, cooled, heat, heated, say};

/// Thermal vias under a pad: the heat goes through the plating and the laminate side by side.
#[test]
fn heat_through_vias() {
    let mut b = board(2, 35.0, 1.5);
    let whole = || slab(0.0, 0.0, 20.0, 20.0);
    edge(&mut b, whole());
    copper(&mut b, A, F, vec![whole()]);
    copper(&mut b, A, LayerId(1), vec![whole()]);
    for i in 0..400 {
        via(
            &mut b,
            A,
            Point::mm(0.5 + (i % 20) as f64, 0.5 + (i / 20) as f64),
            0.6,
            0.3,
        );
    }
    let pad = smd("1", Point::mm(10.0, 10.0), PadShape::Rect, 20.0, 20.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(0.0), 10.0);
    s.air.film = Some([0.0, 500.0]);
    let h = heat(&b, &s);
    // Each via serves a cell of one square millimetre. Heat gathers through the copper around it,
    // taken as a disc of the same area, on both layers.
    let (r, far, sheet) = (0.15e-3f64, (1e-6 / PI).sqrt(), K * 35e-6 + 0.81 * 0.75e-3);
    let n = 2000;
    let mean = |f: &dyn Fn(f64) -> f64| {
        let d = (far - r) / n as f64;
        (0..n)
            .map(|i| r + (i as f64 + 0.5) * d)
            .map(|x| f(x) * TAU * x * d)
            .sum::<f64>()
    };
    let gather = mean(&|x| (far * far * (x / r).ln() - (x * x - r * r) / 2.0) / (2.0 * sheet)) / 1e-12;
    let via = 1.0 / (1.5e-3 / (K * PI * 20e-6 * 0.32e-3) + 2.0 * gather);
    let conduct = 400.0 * (via + 0.29 * 1e-6 / 1.5e-3);
    // The edges take their share evenly from top to bottom.
    let through = h.out[1] + h.out[2] / 2.0;
    let bottom = h.out[1] / (500.0 * 4e-4);
    let got = h.parts[0].board - 20.0 - bottom;
    assert!(say("400 vias, top to bottom, K", got, through / conduct, h.error) < 0.03);
}

/// A single via gives its heat to the laminate it goes through, like a fin that ends at the far side.
#[test]
fn via_warms_the_laminate_around_it() {
    let mut b = board(2, 35.0, 4.0);
    edge(&mut b, round(0.0, 0.0, 60.0, 256));
    via(&mut b, A, Point::ZERO, 1.02, 1.0);
    let pad = smd("1", Point::ZERO, PadShape::Circle, 1.02, 1.02, A, F);
    add(&mut b, part("X", Point::ZERO, vec![pad]));
    let mut s = heated(cooled(20.0), 0.1);
    s.copper.plating_um = 200.0;
    let h = heat(&b, &s);
    // The laminate is a plate cooled on both faces, a little warmer inside than on them.
    let film: f64 = 1.0 / (1.0 / 20.0 + 4e-3 / 6.0 / 0.29);
    let mr = (2.0 * film / (0.81 * 4e-3)).sqrt() * 0.5e-3;
    let sideways = TAU * 0.81 * mr * bessel(mr).1 / bessel(mr).0;
    let along = K * PI * 0.2e-3 * 1.2e-3;
    let shed = (sideways * along).sqrt() * ((sideways / along).sqrt() * 4e-3).tanh();
    let got = h.parts[0].board - 20.0;
    assert!(say("via in a disc of laminate, K", got, 0.1 / shed, h.error) < 0.02);
}
