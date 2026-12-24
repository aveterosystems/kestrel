//! Resistance of copper whose shape has a known answer.

use std::f64::consts::{PI, TAU};

use ecad_model::*;
use ecad_sim::*;

use crate::small_boards::*;
use crate::{RHO, SQUARE, say, setup};

fn spot(pad: &str) -> Spot {
    Spot::Pins(pins("X", pad, "A"))
}

/// Ohms from pad 1 to pad 2 of X. The true error must stay below the estimated one.
fn ohms(b: &Board, name: &str, exact: f64) {
    for error in [0.01, 0.002] {
        let aim = Aim {
            error,
            ..Default::default()
        };
        let r = Solver::new(b)
            .resistance(&setup(), &spot("1"), &spot("2"), &aim, &Control::default())
            .unwrap();
        let wrong = say(name, r.ohms * 1e3, exact * 1e3, r.error);
        assert!(wrong <= r.error, "{name}: off by {wrong}, estimated {}", r.error);
        assert!(wrong < error, "{name}: off by {wrong}");
    }
}

#[test]
fn straight_strip() {
    let mut b = board(1, 35.0, 1.6);
    // Contacts across the whole width, so the current is even.
    copper(&mut b, A, F, vec![slab(0.0, 0.0, 52.0, 2.0)]);
    let p = |n, x| smd(n, Point::mm(x, 1.0), PadShape::Rect, 1.0, 2.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![p("1", 0.5), p("2", 51.5)]));
    ohms(&b, "strip, mΩ", 25.0 * SQUARE);
}

fn ring_pad(name: &str, inner: f64, outer: f64, layer: LayerId) -> Pad {
    let mut p = smd(
        name,
        Point::mm(outer - 1.0, 0.0),
        PadShape::Circle,
        0.002,
        0.002,
        A,
        layer,
    );
    let rings = vec![round(1.0 - outer, 0.0, outer, 256), round(1.0 - outer, 0.0, inner, 256)];
    let solid = Shape {
        kind: ShapeKind::Polygon(rings),
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::Solid,
        layer,
        net: A,
        src: None,
    };
    p.shape = PadShape::Custom {
        rect: false,
        parts: vec![solid],
    };
    p
}

#[test]
fn ring_from_inner_to_outer_edge() {
    let mut b = board(1, 35.0, 1.6);
    copper(&mut b, A, F, vec![round(0.0, 0.0, 10.0, 256)]);
    let inner = smd("1", Point::ZERO, PadShape::Circle, 2.0, 2.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![inner, ring_pad("2", 8.0, 10.0, F)]));
    ohms(&b, "ring, mΩ", 8f64.ln() / TAU * SQUARE);
}

#[test]
fn right_angled_corner() {
    let mut b = board(1, 35.0, 1.6);
    let l = [(0., 0.), (12., 0.), (12., 1.), (1., 1.), (1., 12.), (0., 12.)];
    copper(&mut b, A, F, vec![l.map(|(x, y)| Point::mm(x, y)).to_vec()]);
    let end = |n, x, y| smd(n, Point::mm(x, y), PadShape::Rect, 1.0, 1.0, A, F);
    add(
        &mut b,
        part("X", Point::ZERO, vec![end("1", 11.5, 0.5), end("2", 0.5, 11.5)]),
    );
    ohms(&b, "corner, mΩ", (20.0 + 0.5587) * SQUARE);
}

#[test]
fn two_round_contacts_on_a_sheet() {
    let mut b = board(1, 35.0, 1.6);
    copper(&mut b, A, F, vec![round(0.0, 0.0, 40.0, 720)]);
    let c = |n, x| smd(n, Point::mm(x, 0.0), PadShape::Circle, 1.0, 1.0, A, F);
    add(&mut b, part("X", Point::ZERO, vec![c("1", -5.0), c("2", 5.0)]));
    let x = (5.0f64 / 40.0).powi(2);
    ohms(
        &b,
        "two contacts, mΩ",
        (10f64.acosh() + ((1.0 + x) / (1.0 - x)).ln()) / PI * SQUARE,
    );
}

#[test]
fn via_through_four_layers() {
    let mut b = board(4, 35.0, 0.5);
    let last = LayerId(3);
    for l in 0..4 {
        copper(&mut b, A, LayerId(l), vec![round(0.0, 0.0, 10.0, 256)]);
    }
    via(&mut b, A, Point::ZERO, 0.6, 0.3);
    add(
        &mut b,
        part(
            "X",
            Point::ZERO,
            vec![ring_pad("1", 8.0, 10.0, F), ring_pad("2", 8.0, 10.0, last)],
        ),
    );
    // Two sheets from the wall of the hole outwards, and the plating between them.
    let barrel = RHO * 3.0 * 0.535e-3 / (PI * 20e-6 * 0.32e-3);
    ohms(&b, "via, mΩ", 2.0 * (8f64 / 0.15).ln() / TAU * SQUARE + barrel);
}
