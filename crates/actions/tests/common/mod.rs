//! A small board to take actions on. Lengths are in millimetres.
#![allow(dead_code)]

#[path = "../../../connect/tests/common/sketch.rs"]
pub mod sketch;

use std::sync::Arc;

use ecad_actions::{Done, Draft, Start, Watch, find};
use ecad_model::*;
use serde_json::Value;

const EDGE: u8 = 4;

/// A board of 20 mm by 20 mm with four copper layers, L0 to L3, and three nets from U1 on the left to U2 on the right,
/// whose pads are in the other order, so that they cross.
pub fn board() -> Board {
    let mut board = sketch::board(4, 3);
    Arc::make_mut(&mut board.layers).push(Layer {
        name: "Edge.Cuts".into(),
        title: None,
        kind: LayerKind::Edge,
        side: Side::Inner,
    });
    board.classes = Arc::new(vec![NetClass {
        name: "Default".into(),
        clearance: Some(mm(0.2)),
        track_width: Some(mm(0.2)),
        via_size: Some(mm(0.6)),
        via_drill: Some(mm(0.3)),
        ..NetClass::default()
    }]);
    let corners = [(-10., -10.), (10., -10.), (10., 10.), (-10., 10.), (-10., -10.)];
    let side = |ends: &[sketch::At]| sketch::line(EDGE, 0, ends[0], ends[1]);
    board.shapes = corners.windows(2).map(side).collect::<Vec<_>>().into();
    let pads = |order: [u32; 3]| order.into_iter().zip([-3., 0., 3.]);
    let pads = |order| pads(order).map(|(net, y)| sketch::pad(net, (0., y))).collect();
    board.footprints = Arc::new(vec![
        part("U1", (-6., 0.), pads([1, 2, 3])),
        part("U2", (6., 0.), pads([3, 2, 1])),
    ]);
    board
}

fn part(reference: &str, place: sketch::At, pads: Vec<Pad>) -> Arc<Footprint> {
    let reference = Property {
        name: "Reference".into(),
        value: reference.into(),
        text: None,
    };
    Arc::new(Footprint {
        properties: vec![reference],
        ..sketch::part(place, pads)
    })
}

/// A design that is only a board.
pub fn of(board: Board) -> Start {
    Start {
        board,
        ..Start::default()
    }
}

/// The same with a schematic of one empty sheet.
pub fn with_sheet(board: Board) -> Start {
    let top = SheetInstance {
        sheet: 0,
        parent: None,
        name: "Top".into(),
        path: "/top".into(),
        page: "1".into(),
    };
    Start {
        schematic: Schematic {
            instances: Arc::new(vec![top]),
            sheets: vec![Arc::new(Sheet::default())].into(),
            ..Schematic::default()
        },
        ..of(board)
    }
}

pub fn draft() -> Draft {
    Draft::new(of(board())).unwrap()
}

/// The same with the names of both parts on the silkscreen, over their middle pads.
pub fn draft_with_names() -> Draft {
    let mut board = board();
    let silk = LayerId(board.layers.len() as u8);
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    Arc::make_mut(&mut board.layers).extend([layer("F.SilkS", LayerKind::Silk), layer("F.Mask", LayerKind::Mask)]);
    for part in Arc::make_mut(&mut board.footprints) {
        let part = Arc::make_mut(part);
        part.pads
            .iter_mut()
            .for_each(|pad| pad.layers.insert(LayerId(silk.0 + 1)));
        part.properties[0].text = Some(name_on(silk, part.reference()));
    }
    Draft::new(of(board)).unwrap()
}

pub fn name_on(layer: LayerId, says: &str) -> Text {
    Text {
        text: says.into(),
        at: Point::ZERO,
        angle: 0.0,
        style: TextStyle {
            size: (mm(1.0), mm(1.0)),
            thickness: Some(mm(0.15)),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        room: None,
        layer,
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    }
}

const PINS: &str = "number, name, type
1, VDD, power
2, SCK, input
3, VSS, ground
4, SDI, bidirectional
5, SDO, bidirectional
6, INT, output
7, CSB, input
8, NC, not connected";

/// A draft with an empty sheet and one kind of chip to draw.
pub fn draft_with_chip() -> Draft {
    let mut draft = Draft::new(with_sheet(board())).unwrap();
    let pads = (1..=8)
        .map(|n| format!("{n}, {}, 0, 0.5, 1", n * 2))
        .collect::<Vec<_>>()
        .join("\n");
    let footprint = serde_json::json!({ "style": "drawn", "name": "Chip", "source": "a drawing", "body": [16, 2],
                            "pads": format!("number, x, y, width, height\n{pads}") });
    take(&mut draft, "make_footprint", footprint).unwrap();
    let symbol =
        serde_json::json!({ "name": "Chip", "footprint": "Project_parts:Chip", "source": "a table", "pins": PINS });
    take(&mut draft, "make_symbol", symbol).unwrap();
    draft
}

/// A new part of that kind.
pub fn chip(reference: &str) -> Value {
    serde_json::json!({ "reference": reference, "symbol": "Project_parts:Chip", "group": "Sensor" })
}

/// Takes an action by its name.
pub fn take(draft: &mut Draft, name: &str, given: Value) -> Result<Done, String> {
    draft.take(find(name).unwrap(), &given, Watch::default())
}
