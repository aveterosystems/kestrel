//! How areas join the pads under chips once those have vias.

mod common;

use std::sync::Arc;

use common::{board, of, take};
use ecad_actions::Draft;
use ecad_model::*;
use serde_json::json;

/// U1 made into a chip with a ring of pads and a large one of net 2 inside it, with a hole of the same number.
fn draft(own: Option<PadJoin>) -> Draft {
    let mut board = board();
    let part = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    let pad = |number: &str, net, (x, y), size| Pad {
        number: number.into(),
        shape: PadShape::Rect,
        size: (mm(size), mm(size)),
        ..common::sketch::pad(net, (x, y))
    };
    let ring = [(-2.5, -2.5), (-2.5, 2.5), (2.5, 2.5), (2.5, -2.5)];
    part.pads = ring.iter().map(|&place| pad("1", 1, place, 0.5)).collect();
    part.pads.push(pad("5", 2, (0., 0.), 3.));
    part.pads[4].joining.join = own;
    part.pads.push(Pad {
        kind: PadKind::Through,
        drill: Some((mm(0.3), mm(0.3))),
        layers: common::sketch::on(&[0, 1, 2, 3]),
        ..pad("5", 2, (0., 0.), 0.6)
    });
    Draft::new(of(board)).unwrap()
}

fn joins(draft: &Draft) -> Vec<Option<PadJoin>> {
    let pads = &draft.board().footprints[0].pads;
    pads.iter().map(|pad| pad.joining.join).collect()
}

#[test]
fn areas_join_the_pad_under_a_chip_and_its_holes_solid() {
    let mut draft = draft(None);
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0", "L3"] })).unwrap();
    let done = take(&mut draft, "add_pad_vias", json!({ "nets": ["1"] })).unwrap();
    assert!(!done.said.contains("solid"), "{}", done.said);
    let done = take(&mut draft, "add_pad_vias", json!({})).unwrap();
    assert!(done.said.contains("Areas join U1.5 solid now."), "{}", done.said);
    let solid = Some(PadJoin::Solid);
    assert_eq!(joins(&draft), [None, None, None, None, solid, solid]);
    let again = take(&mut draft, "add_pad_vias", json!({})).unwrap();
    assert!(!again.said.contains("solid"), "{}", again.said);
    draft.undo().unwrap();
    assert_eq!(joins(&draft), [None; 6], "one step");
}

#[test]
fn spokes_that_the_pad_itself_asks_for_stay() {
    let mut draft = draft(Some(PadJoin::Spokes));
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L0", "L3"] })).unwrap();
    take(&mut draft, "add_pad_vias", json!({})).unwrap();
    assert_eq!(joins(&draft)[4], Some(PadJoin::Spokes));
}

#[test]
fn a_pad_under_a_chip_has_its_grid_before_the_tracks_are_laid() {
    let mut draft = draft(None);
    take(&mut draft, "add_area", json!({ "net": "2", "layers": ["L3"] })).unwrap();
    let done = take(&mut draft, "route_nets", json!({})).unwrap();
    assert!(done.said.contains("under chips"), "{}", done.said);
    let of_ground = draft.board().vias.iter().filter(|via| via.net == NetId(2)).count();
    assert!(of_ground >= 4, "{of_ground}");
}
