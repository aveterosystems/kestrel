//! Small boards built by hand. Places are in millimetres.
#![allow(dead_code)]

use std::sync::Arc;

use ecad_model::*;

pub type At = (f64, f64);

pub fn at((x, y): At) -> Point {
    Point::new(mm(x), mm(y))
}

pub fn on(layers: &[u8]) -> LayerSet {
    layers.iter().copied().map(LayerId).collect()
}

/// A board with some copper layers and the nets "1", "2" and so on.
pub fn board(layers: u8, nets: u32) -> Board {
    let layer = |i: u8| Layer {
        name: format!("L{i}").into(),
        title: None,
        kind: LayerKind::Copper(CopperUse::Signal),
        side: Side::Inner,
    };
    let net = |i: u32| Net {
        name: if i == 0 { "".into() } else { i.to_string().into() },
        class: 0,
    };
    Board {
        layers: Arc::new((0..layers).map(layer).collect()),
        nets: Arc::new((0..=nets).map(net).collect()),
        ..Board::default()
    }
}

/// 0.2 mm wide.
pub fn track(net: u32, layer: u8, start: At, end: At) -> Track {
    Track {
        shape: TrackShape::Line {
            start: at(start),
            end: at(end),
        },
        width: mm(0.2),
        layer: LayerId(layer),
        net: NetId(net),
        locked: false,
        src: None,
    }
}

/// 0.6 mm wide with a hole of 0.3 mm, and rings on every layer it runs through.
pub fn via(net: u32, (top, bottom): (u8, u8), place: At) -> Via {
    Via {
        at: at(place),
        size: mm(0.6),
        drill: mm(0.3),
        kind: ViaKind::Through,
        span: (LayerId(top), LayerId(bottom)),
        pads: (top..=bottom).map(LayerId).collect(),
        net: NetId(net),
        locked: false,
        src: None,
    }
}

/// Round, 1 mm wide, on the first layer only.
pub fn pad(net: u32, place: At) -> Pad {
    Pad {
        number: "1".into(),
        kind: PadKind::Smd,
        shape: PadShape::Circle,
        at: at(place),
        angle: 0.0,
        size: (mm(1.0), mm(1.0)),
        offset: Point::ZERO,
        drill: None,
        layers: on(&[0]),
        net: NetId(net),
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    }
}

pub fn part(place: At, pads: Vec<Pad>) -> Footprint {
    Footprint {
        library: "".into(),
        uuid: "".into(),
        place: Placement {
            at: at(place),
            angle: 0.0,
        },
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
        pad_join: None,
        template: None,
        src: None,
    }
}

/// A zone whose filled pieces are boxes, each from one corner to the other.
pub fn zone(net: u32, layer: u8, fills: &[(At, At)]) -> Zone {
    let fill = |&(a, b): &(At, At)| ZoneFill {
        layer: LayerId(layer),
        outline: [a, (b.0, a.1), b, (a.0, b.1)].map(at).to_vec(),
        island: false,
    };
    Zone {
        name: None,
        net: NetId(net),
        layers: on(&[layer]),
        outline: Vec::new(),
        fills: fills.iter().map(fill).collect(),
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Spokes,
        spoke_gap: 0,
        spoke_width: 0,
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    }
}

pub fn line(layer: u8, net: u32, start: At, end: At) -> Shape {
    Shape {
        kind: ShapeKind::Line {
            start: at(start),
            end: at(end),
        },
        width: mm(0.2),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(layer),
        net: NetId(net),
        src: None,
    }
}
