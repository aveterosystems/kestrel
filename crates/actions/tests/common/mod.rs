//! A small board to take actions on. Lengths are in millimetres.
#![allow(dead_code)]

#[path = "../../../connect/tests/common/sketch.rs"]
pub mod sketch;

use std::sync::Arc;

use ecad_actions::{Done, Draft, find};
use ecad_model::*;
use ecad_route::Watch;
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

pub fn draft() -> Draft {
    Draft::new(board(), DesignSettings::default()).unwrap()
}

/// Takes an action by its name.
pub fn take(draft: &mut Draft, name: &str, given: Value) -> Result<Done, String> {
    draft.take(find(name).unwrap(), &given, Watch::default())
}
