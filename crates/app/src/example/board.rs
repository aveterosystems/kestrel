//! The example board, put together from its layers, parts and copper.

use std::sync::Arc;

use ecad_model::*;

use crate::example::{
    copper::{GROUND, ground_vias, plane, routes},
    footprints::footprints,
    layers::{layers, stackup},
    schematic::sheets,
};

/// Name, clearance, track width, via size and drill, then the width and gap of pairs.
pub(super) const CLASSES: [(&str, f64, f64, f64, f64, f64, f64); 3] = [
    ("Default", 0.15, 0.25, 0.45, 0.2, 0.125, 0.2),
    ("Power", 0.15, 0.4, 0.6, 0.3, 0.3, 0.2),
    ("USB pair", 0.2, 0.125, 0.45, 0.2, 0.125, 0.15),
];

/// The nets, numbered as they are first asked for.
pub(super) struct NetList(Vec<Net>);

impl NetList {
    fn new() -> Self {
        let ground = Net {
            name: "GND".into(),
            class: 1,
        };
        Self(vec![Net::default(), ground])
    }

    pub(super) fn number(&mut self, name: &str) -> NetId {
        if name.is_empty() {
            return NetId::NONE;
        }
        let at = self.0.iter().position(|n| &*n.name == name).unwrap_or_else(|| {
            let class = match name {
                "VSYS" | "VDD" | "+BATT" | "VBUS" | "USB.VBUS" | "SW1" | "SW2" => 1,
                "USB.D+" | "USB.D-" => 2,
                _ => 0,
            };
            let name = name.into();
            self.0.push(Net { name, class });
            self.0.len() - 1
        });
        NetId(at as u32)
    }
}

pub(super) fn build() -> (Board, Schematic) {
    let mut nets = NetList::new();
    let (footprints, pads) = footprints(&mut nets);
    let (vdd, vsys) = (nets.number("VDD"), nets.number("VSYS"));
    let (tracks, mut vias) = routes(&nets.0, &pads);
    vias.extend(ground_vias(&pads));
    let zones = vec![plane(GROUND, &[1, 3, 5, 6]), plane(vdd, &[2]), plane(vsys, &[4])];
    let layers = layers();
    let edge = LayerId(layers.len() as u8 - 1);
    let title = Title {
        title: "Example Feather".into(),
        paper: "A4".into(),
        ..Default::default()
    };
    let board = Board {
        thickness: mm(1.6),
        title: title.clone(),
        layers: layers.into(),
        stackup: stackup().into(),
        limits: Limits {
            track_width: Some(mm(0.1)),
            hole: Some(mm(0.2)),
            annular_ring: Some(mm(0.05)),
            edge_clearance: Some(mm(0.127)),
            ..Default::default()
        }
        .into(),
        classes: Arc::new(classes()),
        nets: nets.0.into(),
        tracks: tracks.into(),
        vias: vias.into(),
        zones: zones.into(),
        footprints: footprints.into(),
        shapes: vec![outline(edge)].into(),
        ..Default::default()
    };
    (board, sheets(title))
}

fn classes() -> Vec<NetClass> {
    CLASSES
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
        .collect()
}

fn outline(layer: LayerId) -> Shape {
    Shape {
        kind: ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(58.4, 22.9),
            radius: mm(2.5),
        },
        width: mm(0.1),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer,
        net: NetId::NONE,
        src: None,
    }
}
