//! Boards made up for the tests: boxes with pads, all beside the board at first.
#![allow(dead_code)]

use std::sync::Arc;

use ecad_model::*;
use ecad_place::*;
use ecad_rules::{Rules, shape::Strokes};

pub const TOP: LayerId = LayerId(0);
pub const BOTTOM: LayerId = LayerId(1);
const YARD: LayerId = LayerId(2);
const YARD_BELOW: LayerId = LayerId(3);
pub const EDGE: LayerId = LayerId(4);

/// A part of a width and height, in millimetres, with its middle at its origin and pads at places on nets.
pub fn part(name: &str, size: (f64, f64), pads: &[(f64, f64, u32)]) -> Footprint {
    let corner = Point::mm(size.0 / 2.0, size.1 / 2.0);
    let pad = |(n, &(x, y, net)): (usize, &(f64, f64, u32))| Pad {
        number: (n + 1).to_string().into(),
        shape: PadShape::Rect,
        at: Point::mm(x, y),
        size: (mm(0.4), mm(0.4)),
        layers: std::iter::once(TOP).collect(),
        net: NetId(net),
        ..Pad::default()
    };
    Footprint {
        properties: vec![Property {
            name: "Reference".into(),
            value: name.into(),
            text: None,
        }],
        shapes: vec![rect(Point::ZERO - corner, corner, YARD)],
        pads: pads.iter().enumerate().map(pad).collect(),
        ..Footprint::default()
    }
}

/// A resistor in a 0603 case between two nets.
pub fn small(name: &str, one: u32, other: u32) -> Footprint {
    part(name, (3.0, 1.5), &[(-0.8, 0.0, one), (0.8, 0.0, other)])
}

/// A board of a width and height in millimetres with its corner at the origin.
pub fn board(size: (f64, f64), parts: Vec<Footprint>) -> Board {
    let layer = |name: &str, kind: LayerKind, side: Side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let copper = LayerKind::Copper(CopperUse::Signal);
    let nets = parts
        .iter()
        .flat_map(|f| f.pads.iter().map(|pad| pad.net.0))
        .max()
        .unwrap_or(0);
    let net = |n: u32| Net {
        name: if n == 0 { "".into() } else { format!("N{n}").into() },
        class: 0,
    };
    let beside = |(n, f): (usize, Footprint)| Footprint {
        place: Placement {
            at: Point::mm(-100.0 - 40.0 * n as f64, -100.0),
            angle: 0.0,
        },
        ..f
    };
    Board {
        layers: Arc::new(vec![
            layer("F.Cu", copper, Side::Top),
            layer("B.Cu", copper, Side::Bottom),
            layer("F.CrtYd", LayerKind::Courtyard, Side::Top),
            layer("B.CrtYd", LayerKind::Courtyard, Side::Bottom),
            layer("Edge.Cuts", LayerKind::Edge, Side::Inner),
        ]),
        nets: Arc::new((0..=nets).map(net).collect()),
        footprints: Arc::new(parts.into_iter().enumerate().map(beside).map(Arc::new).collect()),
        shapes: Arc::new(vec![rect(Point::ZERO, Point::mm(size.0, size.1), EDGE)]),
        ..Board::default()
    }
}

pub fn rect(a: Point, b: Point, layer: LayerId) -> Shape {
    Shape {
        kind: ShapeKind::Rect { a, b, radius: 0 },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer,
        net: NetId::NONE,
        src: None,
    }
}

/// An area where no part may be.
pub fn keepout(from: (f64, f64), to: (f64, f64)) -> Zone {
    let corners = [from, (to.0, from.1), to, (from.0, to.1)];
    Zone {
        name: None,
        net: NetId::NONE,
        fills: Vec::new(),
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Solid,
        spoke_gap: 0,
        spoke_width: 0,
        pour: Pour::default(),
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
        layers: [TOP, BOTTOM].into_iter().collect(),
        outline: vec![corners.iter().map(|&(x, y)| Point::mm(x, y)).collect()],
        keepout: Some(Keepout {
            footprints: true,
            ..Keepout::default()
        }),
    }
}

pub fn change(board: &mut Board, part: usize, how: impl FnOnce(&mut Footprint)) {
    how(Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[part]));
}

pub fn put(board: &mut Board, part: usize, x: f64, y: f64) {
    change(board, part, |f| f.place.at = Point::mm(x, y));
}

pub fn rules(board: &Board) -> Rules {
    Rules::new(board, &DesignSettings::default(), |_, _, _| Strokes::default())
}

pub fn wish(need: Need) -> Wish {
    Wish { need, weight: 5.0 }
}

/// The best layout for some wishes and the board with it, which has no overlaps.
pub fn placed(board: &Board, wishes: Vec<Wish>) -> (Layout, Board) {
    let rules = rules(board);
    let request = Request {
        wishes,
        tries: 4,
        ..Request::new(&rules)
    };
    let layout = place(&request, &Progress::default())
        .unwrap_or_else(|e| panic!("{e}"))
        .remove(0);
    assert_eq!(layout.measures.overlaps, 0);
    let after = layout.command().on(board).unwrap().board;
    (layout, after)
}

/// The box round the courtyard of a part, by its outline alone.
pub fn around(board: &Board, part: usize) -> Rect {
    let f = &board.footprints[part];
    let ShapeKind::Rect { a, b, .. } = f.shapes[0].kind else {
        panic!("made with a box")
    };
    Rect::around([f.place.apply(a), f.place.apply(b)])
}

pub fn pad(board: &Board, part: usize, pad: usize) -> Point {
    let f = &board.footprints[part];
    f.place.apply(f.pads[pad].at)
}

pub fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}
