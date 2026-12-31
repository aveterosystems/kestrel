//! Small boards built by hand, for the checks against exact answers.
#![allow(dead_code)]

use ecad_model::*;

pub fn part(name: &str, at: Point, pads: Vec<Pad>) -> Footprint {
    Footprint {
        library: "Test:Part".into(),
        uuid: name.into(),
        place: Placement { at, angle: 0.0 },
        properties: vec![Property {
            name: "Reference".into(),
            value: name.into(),
            text: None,
        }],
        pads,
        ..Footprint::default()
    }
}

pub const F: LayerId = LayerId(0);

/// A board with this many copper layers, all of one thickness, and laminate between them.
pub fn board(copper: usize, copper_um: f64, gap_mm: f64) -> Board {
    let mut layers = vec![];
    let mut stackup = vec![];
    for i in 0..copper {
        let (name, side) = match i {
            0 => ("F.Cu".to_string(), Side::Top),
            i if i + 1 == copper => ("B.Cu".to_string(), Side::Bottom),
            i => (format!("In{i}.Cu"), Side::Inner),
        };
        let sheet = |name: &str, kind, thickness| StackLayer {
            name: name.into(),
            kind,
            thickness,
            material: None,
            colour: None,
            permittivity: None,
            loss_tangent: None,
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        };
        if i > 0 {
            stackup.push(sheet("Laminate", StackKind::Core, mm(gap_mm)));
        }
        stackup.push(sheet(
            &name,
            StackKind::Copper(LayerId(i as u8)),
            mm(copper_um / 1000.0),
        ));
        layers.push(Layer {
            name: name.as_str().into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side,
        });
    }
    if copper == 1 {
        stackup.push(StackLayer {
            name: "Laminate".into(),
            kind: StackKind::Core,
            thickness: mm(gap_mm),
            ..stackup[0].clone()
        });
    }
    layers.push(Layer {
        name: "Edge.Cuts".into(),
        title: None,
        kind: LayerKind::Edge,
        side: Side::Top,
    });
    layers.push(Layer {
        name: "F.Fab".into(),
        title: None,
        kind: LayerKind::Fab,
        side: Side::Top,
    });
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    Board {
        layers: layers.into(),
        stackup: stackup.into(),
        nets: vec![net(""), net("A"), net("GND"), net("B")].into(),
        ..Default::default()
    }
}

/// Sets the laminate between each copper layer and the next, in millimetres.
pub fn gaps(b: &mut Board, apart: &[f64]) {
    let stackup = std::sync::Arc::make_mut(&mut b.stackup).iter_mut();
    for (layer, &gap) in stackup.filter(|l| l.kind == StackKind::Core).zip(apart) {
        layer.thickness = mm(gap);
    }
}

pub const A: NetId = NetId(1);
pub const GND: NetId = NetId(2);

/// The same part, called after its package, with the outline of its body on the fabrication layer.
pub fn with_body(b: &Board, mut fp: Footprint, package: &str, outline: Vec<Point>) -> Footprint {
    fp.library = format!("Test:{package}").into();
    fp.shapes.push(Shape {
        kind: ShapeKind::Polygon(vec![outline]),
        width: mm(0.1),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(b.layers.iter().position(|l| l.kind == LayerKind::Fab).unwrap() as u8),
        net: NetId::NONE,
        src: None,
    });
    fp
}

/// Filled copper with exactly these outlines: the first outside, the rest holes.
pub fn copper(b: &mut Board, net: NetId, layer: LayerId, outline: Polygon) {
    std::sync::Arc::make_mut(&mut b.shapes).push(Shape {
        kind: ShapeKind::Polygon(outline),
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::Solid,
        layer,
        net,
        src: None,
    });
}

pub fn slab(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::mm(x0, y0),
        Point::mm(x1, y0),
        Point::mm(x1, y1),
        Point::mm(x0, y1),
    ]
}

pub fn round(x: f64, y: f64, r: f64, n: usize) -> Vec<Point> {
    let turn = std::f64::consts::TAU / n as f64;
    // The same area as the circle.
    let r = r * (turn / turn.sin()).sqrt();
    (0..n)
        .map(|i| Point::mm(x + r * (turn * i as f64).cos(), y + r * (turn * i as f64).sin()))
        .collect()
}

pub fn smd(number: &str, at: Point, shape: PadShape, w: f64, h: f64, net: NetId, layer: LayerId) -> Pad {
    Pad {
        number: number.into(),
        kind: PadKind::Smd,
        shape,
        at,
        angle: 0.0,
        size: (mm(w), mm(h)),
        layers: [layer].into_iter().collect(),
        net,
        ..Pad::default()
    }
}

pub fn add(b: &mut Board, fp: Footprint) {
    std::sync::Arc::make_mut(&mut b.footprints).push(fp.into());
}

pub fn track(b: &mut Board, net: NetId, layer: LayerId, width: f64, start: Point, end: Point) {
    std::sync::Arc::make_mut(&mut b.tracks).push(Track {
        shape: TrackShape::Line { start, end },
        width: mm(width),
        layer,
        net,
        locked: false,
        src: None,
    });
}

pub fn via(b: &mut Board, net: NetId, at: Point, size: f64, drill: f64) {
    let copper: LayerSet = b.copper().collect();
    let last = b.copper().last().unwrap();
    std::sync::Arc::make_mut(&mut b.vias).push(Via {
        at,
        size: mm(size),
        drill: mm(drill),
        kind: ViaKind::Through,
        span: (F, last),
        pads: copper,
        net,
        ..Via::default()
    });
}

/// The board's outline.
pub fn edge(b: &mut Board, outline: Vec<Point>) {
    let layer = LayerId(b.layers.iter().position(|l| l.kind == LayerKind::Edge).unwrap() as u8);
    for (i, &start) in outline.iter().enumerate() {
        let end = outline[(i + 1) % outline.len()];
        std::sync::Arc::make_mut(&mut b.shapes).push(Shape {
            kind: ShapeKind::Line { start, end },
            width: mm(0.1),
            style: LineStyle::Solid,
            fill: Fill::None,
            layer,
            net: NetId::NONE,
            src: None,
        });
    }
}

pub fn pins(part: &str, pad: &str, net: &str) -> ecad_sim::Pins {
    ecad_sim::Pins {
        part: part.into(),
        net: net.into(),
        pads: vec![pad.into()],
    }
}
