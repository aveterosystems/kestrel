//! A small board for tests.

use std::sync::Arc;

use ecad_model::*;

pub const TOP: LayerId = LayerId(0);
pub const MIDDLE: LayerId = LayerId(1);
pub const BOTTOM: LayerId = LayerId(2);
pub const SILK: LayerId = LayerId(3);
pub const COURTYARD: LayerId = LayerId(4);

/// Three copper layers, and nets named after their class: `HV`, `USB_P` and `USB_N` in `Fast`, and
/// `GND` in the default class.
pub fn board() -> Board {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let copper = LayerKind::Copper(CopperUse::Signal);
    let net = |name: &str, class| Net {
        name: name.into(),
        class,
    };
    let class = |name: &str, clearance, track_width| NetClass {
        name: name.into(),
        clearance,
        track_width,
        pair_gap: Some(mm(0.15)),
        ..Default::default()
    };
    Board {
        layers: Arc::new(vec![
            layer("F.Cu", copper, Side::Top),
            layer("In1.Cu", copper, Side::Inner),
            layer("B.Cu", copper, Side::Bottom),
            layer("F.SilkS", LayerKind::Silk, Side::Top),
            layer("F.CrtYd", LayerKind::Courtyard, Side::Top),
        ]),
        nets: Arc::new(vec![
            net("", 0),
            net("GND", 0),
            net("HV", 1),
            net("USB_P", 2),
            net("USB_N", 2),
        ]),
        classes: Arc::new(vec![
            class("Default", Some(mm(0.2)), Some(mm(0.25))),
            class("HV", Some(mm(2.0)), None),
            class("Fast", Some(mm(0.3)), Some(mm(0.1))),
        ]),
        limits: Arc::new(Limits {
            clearance: Some(mm(0.1)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub const GND: NetId = NetId(1);
pub const HV: NetId = NetId(2);
pub const USB_P: NetId = NetId(3);
pub const USB_N: NetId = NetId(4);

pub fn track(net: NetId, layer: LayerId, from: (f64, f64), to: (f64, f64)) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(from.0, from.1),
            end: Point::mm(to.0, to.1),
        },
        width: mm(0.2),
        layer,
        net,
        locked: false,
        src: None,
    }
}

pub fn via(net: NetId, kind: ViaKind, at: (f64, f64)) -> Via {
    let to = if kind == ViaKind::Through { BOTTOM } else { MIDDLE };
    Via {
        at: Point::mm(at.0, at.1),
        size: mm(0.6),
        drill: mm(0.3),
        kind,
        span: (TOP, to),
        pads: [TOP, to].into_iter().collect(),
        net,
        locked: false,
        src: None,
    }
}

/// A round pad 1 mm wide on the top.
pub fn pad(number: &str, net: NetId, at: (f64, f64)) -> Pad {
    Pad {
        number: number.into(),
        kind: PadKind::Smd,
        shape: PadShape::Circle,
        at: Point::mm(at.0, at.1),
        angle: 0.0,
        size: (mm(1.0), mm(1.0)),
        offset: Point::ZERO,
        drill: None,
        layers: std::iter::once(TOP).collect(),
        net,
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    }
}

pub fn footprint(reference: &str, at: (f64, f64), pads: Vec<Pad>) -> Footprint {
    let property = |name: &str, value: &str| Property {
        name: name.into(),
        value: value.into(),
        text: None,
    };
    Footprint {
        library: "Package:SOIC-8".into(),
        uuid: reference.into(),
        place: Placement {
            at: Point::mm(at.0, at.1),
            angle: 0.0,
        },
        side: Side::Top,
        locked: false,
        properties: vec![property("Reference", reference), property("Sheetname", "/Power/Input/")],
        description: None,
        path: None,
        flags: FootprintFlags::default(),
        pads,
        shapes: vec![Shape {
            kind: ShapeKind::Rect {
                a: Point::mm(-3.0, -3.0),
                b: Point::mm(3.0, 3.0),
                radius: 0,
            },
            width: mm(0.05),
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: COURTYARD,
            net: NetId::NONE,
            src: None,
        }],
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

/// A square zone or rule area on the top.
pub fn zone(name: &str, net: NetId, corner: (f64, f64), side: f64) -> Zone {
    let at = |x: f64, y: f64| Point::mm(corner.0 + x, corner.1 + y);
    Zone {
        name: Some(name.into()),
        net,
        layers: std::iter::once(TOP).collect(),
        outline: vec![vec![at(0.0, 0.0), at(side, 0.0), at(side, side), at(0.0, side)]],
        fills: Vec::new(),
        priority: 0,
        clearance: mm(0.5),
        min_width: mm(0.25),
        join: PadJoin::Spokes,
        spoke_gap: mm(0.5),
        spoke_width: mm(0.4),
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    }
}

pub fn no_text(_: &Board, _: &Text, _: Option<&Footprint>) -> crate::shape::Strokes {
    crate::shape::Strokes::default()
}
