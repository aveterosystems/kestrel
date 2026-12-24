//! A board of 20 by 20 mm with two copper layers, to put a few things on and fill.
#![allow(dead_code)]

use std::sync::Arc;

use ecad_fill::{AreaId, Ask, Control, Filled, Job, Pour, Settings, Strokes, fill};
use ecad_model::*;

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
    pub settings: Settings,
}

pub fn clearance(ask: &Ask) -> Option<Nm> {
    Some(match ask.part {
        ecad_fill::Part::Edge => EDGE_CLEARANCE,
        _ => CLEARANCE,
    })
}

pub fn no_strokes(_: &Text, _: Option<&Footprint>) -> Strokes {
    Strokes::default()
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
        keepout: None,
        teardrop: false,
        locked: false,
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
        offset: Point::ZERO,
        drill: None,
        layers: LayerSet::from_iter([TOP]),
        net: NetId(net),
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        src: None,
    }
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
        Self {
            board: Board {
                layers: Arc::new(layers),
                nets: Arc::new(vec![Net::default(); 4]),
                shapes: Arc::new(vec![edge]),
                ..Default::default()
            },
            settings: Settings::default(),
        }
    }

    pub fn add_area(&mut self, zone: Zone, pour: Pour) -> AreaId {
        let zones = Arc::make_mut(&mut self.board.zones);
        zones.push(Arc::new(zone));
        let id = AreaId::on_board(zones.len() - 1);
        self.settings.pours.insert(id, pour);
        id
    }

    pub fn add_pads(&mut self, pads: Vec<Pad>) {
        let footprint = Footprint {
            library: "".into(),
            uuid: "".into(),
            place: Placement::default(),
            side: Side::Top,
            locked: false,
            properties: Vec::new(),
            description: None,
            path: None,
            flags: FootprintFlags::default(),
            pads,
            shapes: Vec::new(),
            texts: Vec::new(),
            zones: Vec::new(),
            models: Vec::new(),
            net_ties: Vec::new(),
            clearance: None,
            template: None,
            src: None,
        };
        Arc::make_mut(&mut self.board.footprints).push(Arc::new(footprint));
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

    pub fn job<T>(&self, work: impl FnOnce(&Job) -> T) -> T {
        work(&Job {
            board: &self.board,
            settings: &self.settings,
            clearance: &clearance,
            largest: EDGE_CLEARANCE,
            strokes: &no_strokes,
        })
    }

    pub fn fill(&self) -> Filled {
        self.job(|job| fill(job, &Control::default())).unwrap()
    }
}

/// In square millimetres.
pub fn copper(filled: &Filled, area: AreaId) -> f64 {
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
pub fn has(filled: &Filled, area: AreaId, x: f64, y: f64) -> bool {
    let p = Point::mm(x, y);
    filled.fills(area).iter().filter(|f| f.layer == TOP).any(|f| {
        let next = f.outline.iter().cycle().skip(1);
        let crossed = f.outline.iter().zip(next).filter(|(a, b)| {
            let along = (p.y - a.y) as f64 / (b.y - a.y) as f64;
            (a.y > p.y) != (b.y > p.y) && (p.x as f64) < a.x as f64 + along * (b.x - a.x) as f64
        });
        crossed.count() % 2 == 1
    })
}
