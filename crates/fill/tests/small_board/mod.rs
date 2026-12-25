//! A board of 20 by 20 mm with two copper layers, to put a few things on and fill.
#![allow(dead_code)]

use std::sync::Arc;

use ecad_fill::{Control, Filled, fill};
use ecad_model::*;
use ecad_rules::shape::Strokes;
use ecad_rules::{ItemId, Rules};

pub const TOP: LayerId = LayerId(0);
pub const BOTTOM: LayerId = LayerId(1);
pub const EDGE: LayerId = LayerId(2);
/// Between anything of two nets.
pub const CLEARANCE: Nm = MM / 5;
pub const EDGE_CLEARANCE: Nm = MM / 2;
/// The smallest width of every area.
pub const WIDTH: Nm = MM / 4;

#[derive(Clone)]
pub struct SmallBoard {
    pub board: Board,
    pub settings: DesignSettings,
}

/// A box from two corners, in millimetres.
pub fn square(a: (f64, f64), b: (f64, f64)) -> Vec<Point> {
    [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)]
        .map(|(x, y)| Point::mm(x, y))
        .to_vec()
}

pub fn area(net: u32, priority: u32, outline: Vec<Point>) -> Zone {
    Zone {
        name: None,
        net: NetId(net),
        layers: LayerSet::from_iter([TOP]),
        outline: vec![outline],
        fills: Vec::new(),
        priority,
        clearance: 0,
        min_width: WIDTH,
        join: PadJoin::Spokes,
        spoke_gap: MM / 2,
        spoke_width: MM / 2,
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    }
}

pub fn pad(net: u32, at: Point, size: f64) -> Pad {
    let size = (size * MM as f64) as Nm;
    Pad {
        number: "1".into(),
        kind: PadKind::Smd,
        shape: PadShape::Circle,
        at,
        angle: 0.0,
        size: (size, size),
        layers: LayerSet::from_iter([TOP]),
        net: NetId(net),
        ..Pad::default()
    }
}

/// Drills a hole out again on the top layer.
pub fn drilled_out(width: Nm) -> Option<Box<Machining>> {
    let drill = BackDrill {
        width,
        span: (TOP, TOP),
    };
    let machining = Machining {
        back_drills: [Some(drill), None],
        ..Machining::default()
    };
    Some(machining.into())
}

impl SmallBoard {
    pub fn new() -> Self {
        let layer = |name: &str, kind, side| Layer {
            name: name.into(),
            title: None,
            kind,
            side,
        };
        let copper = LayerKind::Copper(CopperUse::Signal);
        let layers = vec![
            layer("F.Cu", copper, Side::Top),
            layer("B.Cu", copper, Side::Bottom),
            layer("Edge.Cuts", LayerKind::Edge, Side::Inner),
        ];
        let edge = Shape {
            kind: ShapeKind::Rect {
                a: Point::ZERO,
                b: Point::mm(20.0, 20.0),
                radius: 0,
            },
            width: MM / 10,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: EDGE,
            net: NetId::NONE,
            src: None,
        };
        let limits = Limits {
            clearance: Some(CLEARANCE),
            hole_clearance: Some(CLEARANCE),
            edge_clearance: Some(EDGE_CLEARANCE),
            ..Default::default()
        };
        Self {
            board: Board {
                layers: Arc::new(layers),
                nets: Arc::new(vec![Net::default(); 4]),
                shapes: Arc::new(vec![edge]),
                limits: Arc::new(limits),
                ..Default::default()
            },
            settings: DesignSettings::default(),
        }
    }

    pub fn add_area(&mut self, zone: Zone) -> ItemId {
        let zones = Arc::make_mut(&mut self.board.zones);
        zones.push(Arc::new(zone));
        ItemId::Zone(zones.len() as u32 - 1)
    }

    pub fn add_pads(&mut self, pads: Vec<Pad>) {
        let footprint = Footprint {
            pads,
            ..Footprint::default()
        };
        Arc::make_mut(&mut self.board.footprints).push(Arc::new(footprint));
    }

    /// 0.6 mm wide with a hole of 0.3 mm, on both layers.
    pub fn add_via(&mut self, net: u32, at: Point) {
        Arc::make_mut(&mut self.board.vias).push(Via {
            at,
            size: 6 * MM / 10,
            drill: 3 * MM / 10,
            span: (TOP, BOTTOM),
            pads: LayerSet::from_iter([TOP, BOTTOM]),
            net: NetId(net),
            ..Via::default()
        });
    }

    pub fn add_track(&mut self, net: u32, start: (f64, f64), end: (f64, f64)) {
        Arc::make_mut(&mut self.board.tracks).push(Track {
            shape: TrackShape::Line {
                start: Point::mm(start.0, start.1),
                end: Point::mm(end.0, end.1),
            },
            width: MM / 5,
            layer: TOP,
            net: NetId(net),
            locked: false,
            src: None,
        });
    }

    pub fn rules(&self) -> Rules {
        Rules::new(&self.board, &self.settings, |_, _, _| Strokes::default())
    }

    pub fn fill(&self) -> Filled {
        fill(self.rules(), &Control::default()).unwrap()
    }
}

/// In square millimetres.
pub fn copper(filled: &Filled, area: ItemId) -> f64 {
    let twice = |f: &ZoneFill| {
        let next = f.outline.iter().cycle().skip(1);
        let sides = f.outline.iter().zip(next);
        sides
            .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
            .sum::<f64>()
    };
    filled.fills(area).iter().map(|f| twice(f).abs() / 2e12).sum()
}

/// Whether an area has copper at a place on the top layer.
pub fn has(filled: &Filled, area: ItemId, x: f64, y: f64) -> bool {
    has_on(TOP, filled, area, x, y)
}

pub fn has_on(layer: LayerId, filled: &Filled, area: ItemId, x: f64, y: f64) -> bool {
    let p = Point::mm(x, y);
    filled.fills(area).iter().filter(|f| f.layer == layer).any(|f| {
        let next = f.outline.iter().cycle().skip(1);
        let crossed = f.outline.iter().zip(next).filter(|(a, b)| {
            let along = (p.y - a.y) as f64 / (b.y - a.y) as f64;
            (a.y > p.y) != (b.y > p.y) && (p.x as f64) < a.x as f64 + along * (b.x - a.x) as f64
        });
        crossed.count() % 2 == 1
    })
}
