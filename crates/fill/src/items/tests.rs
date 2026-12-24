use std::f64::consts::PI;

use ecad_model::*;
use ecad_rules::shape::Strokes;
use ecad_rules::{Item, Rules};

use super::*;
use crate::region::Region;

fn shape(kind: ShapeKind, width: Nm, fill: Fill) -> Shape {
    Shape {
        kind,
        width,
        style: LineStyle::Solid,
        fill,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    }
}

/// In square millimetres.
fn area(rings: &[crate::outline::Ring]) -> f64 {
    Region::union(rings).area() / 1e12
}

fn drawn(kind: ShapeKind, width: Nm, fill: Fill, grow: Nm) -> f64 {
    let place = Placement {
        at: Point::mm(30.0, 40.0),
        angle: 30.0,
    };
    area(&drawing_outline(&shape(kind, width, fill), &place, grow, false))
}

fn near(value: f64, exact: f64) {
    // Flattened from outside, so never less than the real thing by more than rounding.
    assert!((-0.0005..0.05).contains(&(value - exact)), "{value} is not {exact}");
}

#[test]
fn drawings_have_the_area_they_should() {
    let round = |fill, grow| {
        let kind = ShapeKind::Circle {
            centre: Point::ZERO,
            radius: MM,
        };
        drawn(kind, 200_000, fill, grow)
    };
    near(round(Fill::Solid, 100_000), PI * 1.2 * 1.2);
    near(round(Fill::None, 0), PI * (1.1 * 1.1 - 0.9 * 0.9));
    // Hatching counts as solid, because the lines are too close for copper between them.
    near(round(Fill::Hatch, 0), PI * 1.1 * 1.1);
    let boxed = |radius, fill, grow| {
        let (a, b) = (Point::ZERO, Point::mm(3.0, 2.0));
        drawn(ShapeKind::Rect { a, b, radius }, 0, fill, grow)
    };
    near(boxed(0, Fill::Solid, 100_000), 6.0 + 1.0 + PI * 0.01);
    near(boxed(500_000, Fill::Solid, 0), 6.0 - (4.0 - PI) * 0.25);
    near(boxed(0, Fill::None, 100_000), 2.0 + PI * 0.01 - 4.0 * 0.01);
}

#[test]
fn an_edge_is_as_thin_as_its_middle() {
    let line = ShapeKind::Line {
        start: Point::ZERO,
        end: Point::mm(10.0, 0.0),
    };
    let thin = drawing_outline(&shape(line, MM, Fill::None), &Placement::default(), 250_000, true);
    near(area(&thin), 5.0 + PI * 0.0625);
}

#[test]
fn a_curve_is_followed_closely() {
    // A quarter of a circle to within 0.03 % of its radius.
    let k = 0.552_284_75;
    let kind = ShapeKind::Bezier([
        Point::mm(10.0, 0.0),
        Point::mm(10.0, 10.0 * k),
        Point::mm(10.0 * k, 10.0),
        Point::mm(0.0, 10.0),
    ]);
    near(drawn(kind, 200_000, Fill::None, 0), 10.0 * PI / 2.0 * 0.2 + PI * 0.01);
}

fn pad(shape: PadShape, drill: Option<(Nm, Nm)>) -> Pad {
    Pad {
        number: "1".into(),
        kind: PadKind::Through,
        shape,
        at: Point::mm(1.0, 0.0),
        angle: 90.0,
        size: (2 * MM, MM),
        offset: Point::mm(0.5, 0.0),
        drill,
        layers: LayerSet(1),
        net: NetId::NONE,
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    }
}

fn footprint(pad: Pad) -> Footprint {
    Footprint {
        library: "".into(),
        uuid: "".into(),
        place: Placement {
            at: Point::mm(10.0, 10.0),
            angle: 90.0,
        },
        side: Side::Top,
        locked: false,
        properties: Vec::new(),
        description: None,
        path: None,
        flags: FootprintFlags::default(),
        pads: vec![pad],
        shapes: Vec::new(),
        texts: Vec::new(),
        zones: Vec::new(),
        models: Vec::new(),
        net_ties: Vec::new(),
        clearance: None,
        pad_join: None,
        template: None,
        src: None,
    }
}

#[test]
fn pads_lie_where_their_footprint_puts_them() {
    let footprint = footprint(pad(PadShape::Rect, Some((600_000, 200_000))));
    let rings = pad_outline(&footprint, &footprint.pads[0], 0);
    let bounds = Rect::around(rings.into_iter().flatten());
    // The footprint turns the pad's place up, and the pad's own angle turns its offset up.
    let middle = Point::mm(10.0, 8.5);
    let half = Point::mm(0.5, 1.0);
    assert_eq!(
        bounds,
        Rect {
            min: middle - half,
            max: middle + half
        }
    );
    let hole = hole_outline(&footprint, &footprint.pads[0], 100_000);
    near(area(&hole), 0.4 * 0.4 + PI * 0.04);
    let bounds = Rect::around(hole.into_iter().flatten());
    assert_eq!(
        (bounds.min.y, bounds.max.y),
        (Point::mm(0.0, 8.6).y, Point::mm(0.0, 9.4).y)
    );
}

#[test]
fn a_custom_pad_is_its_anchor_and_its_parts() {
    let part = shape(
        ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(3.0, 0.2),
            radius: 0,
        },
        0,
        Fill::Solid,
    );
    let custom = PadShape::Custom {
        rect: true,
        parts: vec![part],
    };
    let footprint = footprint(pad(custom, None));
    // The tolerance goes round all 10 mm of its edge once more, as in KiCad.
    let grown = area(&pad_outline(&footprint, &footprint.pads[0], 0));
    near(grown, 2.0 + 2.0 * 0.2 + 10.0 * 0.005);
}

#[test]
fn only_what_is_near_is_found() {
    let mut board = Board::default();
    let copper = Layer {
        name: "F.Cu".into(),
        title: None,
        kind: LayerKind::Copper(CopperUse::Signal),
        side: Side::Top,
    };
    board.layers = vec![copper].into();
    let track = |x: f64| Track {
        shape: TrackShape::Line {
            start: Point::mm(x, 0.0),
            end: Point::mm(x, 5.0),
        },
        width: 200_000,
        layer: LayerId(0),
        net: NetId::NONE,
        locked: false,
        src: None,
    };
    board.tracks = vec![track(0.0), track(9.0), track(3.0)].into();
    board.footprints = vec![footprint(pad(PadShape::Rect, None)).into()].into();
    let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
    let nearby = Nearby::new(&rules);
    let area = Rect::around([Point::mm(-1.0, 1.0), Point::mm(4.0, 2.0)]);
    let found = nearby.within(&area, LayerId(0));
    assert_eq!(found.len(), 2);
    assert!(matches!(found[1].item, Item::Track(t) if t.shape == track(3.0).shape));
    assert!(nearby.within(&area, LayerId(1)).is_empty());
    assert_eq!(
        nearby.within(&Rect::around([Point::mm(10.0, 8.5)]), LayerId(0)).len(),
        1
    );
}
