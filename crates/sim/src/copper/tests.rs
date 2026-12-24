//! Outlines whose areas are known exactly.

use std::f64::consts::PI;

use ecad_model::{Arc3, MM, NetId, Pad, PadKind, PadShape, Point, mm};
use i_overlay::core::fill_rule::FillRule;

use super::joining::{cut, doubled_area};
use super::strokes::arc_stroke;
use super::*;

fn area_mm2(rings: &[Vec<Point>]) -> f64 {
    let closed = |r: &Vec<Point>| doubled_area(r) / 2.0;
    rings.iter().map(closed).sum::<f64>().abs() / (MM * MM) as f64
}

#[test]
fn curves_keep_their_area() {
    for r in [0.05, 0.225, 1.0, 20.0] {
        let got = area_mm2(&[circle(Point::mm(100.0, 80.0), mm(r) as f64)]);
        assert!((got / (PI * r * r) - 1.0).abs() < 1e-4, "{r}: {got}");
    }
    let mut ring = vec![];
    let c = Point::mm(3.0, 4.0);
    let arc = Arc3 {
        start: c + Point::mm(2.0, 0.0),
        mid: c + Point::mm(-2.0, 0.0),
        end: c + Point::mm(0.0, -2.0),
    };
    arc_stroke(&arc, mm(0.5) as f64, &mut ring);
    let exact = arc.length() / MM as f64 * 0.5 + PI * 0.25 * 0.25;
    let got = area_mm2(&join(&ring, FillRule::NonZero));
    assert!((got / exact - 1.0).abs() < 2e-3, "{got} {exact}");
}

#[test]
fn overlaps_count_once_and_holes_stay_open() {
    let square = |x: f64, s: f64| {
        vec![
            Point::mm(x, 0.0),
            Point::mm(x + s, 0.0),
            Point::mm(x + s, s),
            Point::mm(x, s),
        ]
    };
    let mut reversed = square(1.0, 2.0);
    reversed.reverse();
    assert_eq!(area_mm2(&join(&[square(0.0, 2.0), reversed], FillRule::NonZero)), 6.0);
    // A hole joined to the outside by a cut, as zone fills are stored.
    let slit = [
        (0., 0.),
        (4., 0.),
        (4., 4.),
        (0., 4.),
        (0., 1.),
        (1., 1.),
        (1., 3.),
        (3., 3.),
        (3., 1.),
        (0., 1.),
    ];
    let ring = slit.map(|(x, y)| Point::mm(x, y)).to_vec();
    assert_eq!(area_mm2(&join(&[ring], FillRule::NonZero)), 12.0);
    let holed = cut(vec![square(0.0, 4.0), square(1.0, 1.0).into_iter().rev().collect()]);
    assert_eq!(area_mm2(&join(&[holed, square(10.0, 1.0)], FillRule::NonZero)), 16.0);
}

#[test]
fn pads_have_the_area_of_their_shape() {
    let base = Pad {
        number: "1".into(),
        kind: PadKind::Smd,
        shape: PadShape::Rect,
        at: Point::mm(1.0, 2.0),
        angle: 30.0,
        size: (mm(2.0), mm(1.0)),
        offset: Point::ZERO,
        drill: None,
        layers: Default::default(),
        net: NetId(1),
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    };
    let cases = [
        (PadShape::Rect, 2.0),
        (PadShape::Oval, 1.0 + PI / 4.0),
        (PadShape::RoundRect { ratio: 0.25 }, 2.0 - (4.0 - PI) / 16.0),
        (
            PadShape::Trapezoid {
                delta: Point::mm(0.0, 0.4),
            },
            2.0,
        ),
        (
            PadShape::Chamfered {
                ratio: 0.2,
                round: 0.0,
                corners: [true, false, false, true],
            },
            2.0 - 0.04,
        ),
    ];
    let fp = crate::small_boards::part("U1", Point::mm(10.0, 10.0), vec![]);
    for (shape, exact) in cases {
        let mut rings = vec![];
        let name = format!("{shape:?}");
        pad(&fp, &Pad { shape, ..base.clone() }, &mut rings);
        let got = area_mm2(&rings);
        assert!((got - exact).abs() < 2e-3, "{name}: {got}, not {exact}");
    }
}
