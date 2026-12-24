//! Placing the example's parts and drawing copper between them.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::*;

use crate::example::{parts::PARTS, schematic::sheets};

const CLASSES: [(&str, f64, f64, f64, f64, f64, f64); 3] = [
    ("Default", 0.15, 0.25, 0.45, 0.2, 0.125, 0.2),
    ("Power", 0.15, 0.4, 0.6, 0.3, 0.3, 0.2),
    ("USB pair", 0.2, 0.125, 0.45, 0.2, 0.125, 0.15),
];

/// Name, thickness in micrometres, material, permittivity, loss.
type Ply = (&'static str, f64, &'static str, Option<f64>, Option<f64>);

const STACK: [Ply; 15] = [
    ("F.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In1.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In2.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In3.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In4.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In5.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In6.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("B.Cu", 35., "Copper", None, None),
];

pub(super) fn build() -> (Board, Schematic) {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let mut layers: Vec<Layer> = STACK
        .iter()
        .filter(|s| s.0.ends_with(".Cu"))
        .map(|s| {
            let side = match s.0 {
                "F.Cu" => Side::Top,
                "B.Cu" => Side::Bottom,
                _ => Side::Inner,
            };
            layer(s.0, LayerKind::Copper(CopperUse::Signal), side)
        })
        .collect();
    for (name, kind) in [
        ("SilkS", LayerKind::Silk),
        ("Mask", LayerKind::Mask),
        ("Paste", LayerKind::Paste),
    ] {
        layers.push(layer(&format!("F.{name}"), kind, Side::Top));
        layers.push(layer(&format!("B.{name}"), kind, Side::Bottom));
    }
    let edge = LayerId(layers.len() as u8);
    layers.push(layer("Edge.Cuts", LayerKind::Edge, Side::Top));

    let mask = |name: &str| StackLayer {
        name: name.into(),
        kind: StackKind::Finish,
        thickness: 10_000,
        material: None,
        colour: Some("Black".into()),
        permittivity: Some(3.3),
        loss_tangent: None,
        roughness: None,
    };
    let mut copper = 0;
    let mut stackup = vec![mask("F.Mask")];
    stackup.extend(STACK.iter().map(|&(name, thick, material, er, loss)| {
        let kind = if name.ends_with(".Cu") {
            copper += 1;
            StackKind::Copper(LayerId(copper - 1))
        } else if name == "core" {
            StackKind::Core
        } else {
            StackKind::Prepreg
        };
        StackLayer {
            name: name.into(),
            kind,
            thickness: (thick * 1e3) as Nm,
            material: Some(material.into()),
            colour: None,
            permittivity: er,
            loss_tangent: loss,
            roughness: None,
        }
    }));
    stackup.push(mask("B.Mask"));

    let mut nets = vec![
        Net::default(),
        Net {
            name: "GND".into(),
            class: 1,
        },
    ];
    let mut find = |name: &str| {
        if name.is_empty() {
            return NetId::NONE;
        }
        let at = nets.iter().position(|n| &*n.name == name).unwrap_or_else(|| {
            let class = match name {
                "VSYS" | "VDD" | "+BATT" | "VBUS" | "USB.VBUS" | "SW1" | "SW2" => 1,
                "USB.D+" | "USB.D-" => 2,
                _ => 0,
            };
            nets.push(Net {
                name: name.into(),
                class,
            });
            nets.len() - 1
        });
        NetId(at as u32)
    };

    let mut footprints = vec![];
    let mut ends: BTreeMap<NetId, Vec<(f64, f64)>> = BTreeMap::new();
    for &(reference, value, library, about, _, at, pins) in PARTS {
        let pins: Vec<&str> = pins.split(' ').collect();
        let pads: Vec<Pad> = pins
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (function, net) = p.split_once('=').unwrap_or((p, ""));
                let net = find(net);
                let (spot, size) = pad_place(library, i, pins.len());
                if net != NetId::NONE {
                    ends.entry(net).or_default().push((at.0 + spot.0, at.1 + spot.1));
                }
                pad(i + 1, function, net, spot, size, library.contains("Castellated"))
            })
            .collect();
        let property = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            text: None,
        };
        footprints.push(Arc::new(Footprint {
            library: library.into(),
            uuid: reference.into(),
            place: Placement {
                at: Point::mm(at.0, at.1),
                angle: 0.,
            },
            side: Side::Top,
            locked: reference.starts_with('J'),
            properties: vec![property("Reference", reference), property("Value", value)],
            description: Some(if about.is_empty() { plain(reference) } else { about }.into()),
            path: None,
            flags: FootprintFlags {
                smd: true,
                ..Default::default()
            },
            pads,
            shapes: vec![],
            texts: vec![],
            zones: vec![],
            models: vec![],
            net_ties: vec![],
            clearance: None,
            src: None,
        }));
    }

    let (vdd, vsys) = (find("VDD"), find("VSYS"));

    // Each net runs from pad to pad: a diagonal, then a straight, changing layer half way when long.
    let (mut tracks, mut vias) = (vec![], vec![]);
    for (&net, ends) in ends.iter().filter(|(n, _)| **n != NetId(1)) {
        let class = &CLASSES[nets[net.0 as usize].class as usize];
        let mut ends = ends.clone();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, pair) in ends.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let d = dx.abs().min(dy.abs());
            let knee = (a.0 + d * dx.signum(), a.1 + d * dy.signum());
            let far = dx.hypot(dy) > 9.;
            let under = [LayerId(7), LayerId(2), LayerId(4)][(net.0 as usize + i) % 3];
            let second = if far { under } else { LayerId(0) };
            if d > 0. {
                tracks.push(line(a, knee, class.2, LayerId(0), net));
            }
            tracks.push(line(knee, b, class.2, second, net));
            if far {
                for at in [knee, b] {
                    vias.push(via(at, class.3, class.4, net));
                }
            }
        }
    }
    for i in 0..60 {
        let at = (2. + (i % 20) as f64 * 2.85, 2.2 + (i / 20) as f64 * 9.);
        vias.push(via(at, 0.45, 0.2, NetId(1)));
    }

    // Every ground pad goes straight down to the ground planes.
    vias.extend(ends[&NetId(1)].iter().map(|at| via(*at, 0.45, 0.2, NetId(1))));

    let ring = |g: f64| {
        let (w, h) = (58.4 - g, 22.9 - g);
        vec![vec![Point::mm(g, g), Point::mm(w, g), Point::mm(w, h), Point::mm(g, h)]]
    };
    let zone = |net, on: &[u8]| {
        Arc::new(Zone {
            name: None,
            net,
            layers: on.iter().map(|l| LayerId(*l)).collect(),
            outline: ring(0.3),
            fills: on
                .iter()
                .map(|l| ZoneFill {
                    layer: LayerId(*l),
                    outline: ring(0.3).concat(),
                    island: false,
                })
                .collect(),
            priority: 0,
            clearance: mm(0.2),
            min_width: mm(0.2),
            join: PadJoin::Spokes,
            spoke_gap: mm(0.3),
            spoke_width: mm(0.3),
            keepout: None,
            teardrop: false,
            locked: false,
            src: None,
        })
    };
    let zones = vec![zone(NetId(1), &[1, 3, 5, 6]), zone(vdd, &[2]), zone(vsys, &[4])];

    let outline = Shape {
        kind: ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(58.4, 22.9),
            radius: mm(2.5),
        },
        width: mm(0.1),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: edge,
        net: NetId::NONE,
        src: None,
    };
    let title = Title {
        title: "Example Feather".into(),
        paper: "A4".into(),
        ..Default::default()
    };
    let classes = CLASSES
        .iter()
        .map(|&(name, gap, track, size, drill, pair, between)| NetClass {
            name: name.into(),
            clearance: Some(mm(gap)),
            track_width: Some(mm(track)),
            via_size: Some(mm(size)),
            via_drill: Some(mm(drill)),
            pair_width: Some(mm(pair)),
            pair_gap: Some(mm(between)),
        })
        .collect();
    let board = Board {
        thickness: mm(1.6),
        title: title.clone(),
        layers: layers.into(),
        stackup: stackup.into(),
        limits: Limits {
            track_width: Some(mm(0.1)),
            hole: Some(mm(0.2)),
            annular_ring: Some(mm(0.05)),
            edge_clearance: Some(mm(0.127)),
            ..Default::default()
        }
        .into(),
        classes: Arc::new(classes),
        nets: nets.into(),
        tracks: tracks.into(),
        vias: vias.into(),
        zones: zones.into(),
        footprints: footprints.into(),
        shapes: vec![outline].into(),
        ..Default::default()
    };
    (board, sheets(title))
}

pub(super) fn line(a: (f64, f64), b: (f64, f64), width: f64, layer: LayerId, net: NetId) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(a.0, a.1),
            end: Point::mm(b.0, b.1),
        },
        width: mm(width),
        layer,
        net,
        locked: false,
        src: None,
    }
}

fn via(at: (f64, f64), size: f64, drill: f64, net: NetId) -> Via {
    Via {
        at: Point::mm(at.0, at.1),
        size: mm(size),
        drill: mm(drill),
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(7)),
        pads: (0..8).map(LayerId).collect(),
        net,
        locked: false,
        src: None,
    }
}

fn plain(reference: &str) -> &'static str {
    match reference.as_bytes()[0] {
        b'C' => "Ceramic capacitor",
        b'R' => "Resistor, 1%",
        _ => "",
    }
}

/// Where a pad sits: in a row for headers, side by side for small parts, else round a chip.
fn pad_place(library: &str, i: usize, count: usize) -> ((f64, f64), (f64, f64)) {
    if library.contains("Castellated") {
        return (((i as f64 - (count as f64 - 1.) / 2.) * 2.54, 0.), (1.7, 2.6));
    }
    if library.contains("USB_C") {
        return ((2.6, (i as f64 - (count as f64 - 1.) / 2.) * 0.5), (1.1, 0.3));
    }
    if count == 2 {
        let half = if library.contains("0402") { 0.48 } else { 0.8 };
        let size = if library.contains("0402") {
            (0.56, 0.62)
        } else {
            (0.8, 0.95)
        };
        return ((if i == 0 { -half } else { half }, 0.), size);
    }
    // The odd pad out in a flat package is the one under the chip.
    if library.contains("QFN") && i + 1 == count && count % 2 == 1 {
        return ((0., 0.), (3.5, 3.5));
    }
    let count = count.next_multiple_of(4);
    let side = count / 4;
    let along = (i % side) as f64 - (side as f64 - 1.) / 2.;
    let pitch = if count > 24 { 0.5 } else { 0.65 };
    let out = side as f64 * pitch / 2. + 0.55;
    match i / side {
        0 => ((-out, along * pitch), (0.8, 0.28)),
        1 => ((along * pitch, out), (0.28, 0.8)),
        2 => ((out, -along * pitch), (0.8, 0.28)),
        _ => ((-along * pitch, -out), (0.28, 0.8)),
    }
}

fn pad(number: usize, function: &str, net: NetId, at: (f64, f64), size: (f64, f64), hole: bool) -> Pad {
    Pad {
        number: number.to_string().into(),
        kind: if hole { PadKind::Through } else { PadKind::Smd },
        shape: PadShape::RoundRect { ratio: 0.2 },
        at: Point::mm(at.0, at.1),
        angle: 0.,
        size: (mm(size.0), mm(size.1)),
        offset: Point::ZERO,
        drill: hole.then(|| (mm(1.), mm(1.))),
        layers: if hole {
            (0..8).map(LayerId).collect()
        } else {
            [LayerId(0)].into_iter().collect()
        },
        net,
        function: Some(function.into()),
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        src: None,
    }
}
