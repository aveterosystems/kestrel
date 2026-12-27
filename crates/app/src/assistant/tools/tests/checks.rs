//! What is said of findings that nothing on the board can change.

use std::sync::Arc;

use ecad_assist::Tools;
use ecad_model::Point;
use gpui::TestAppContext;
use serde_json::json;

use super::tools_for;
use crate::example;

#[gpui::test]
fn pads_too_close_in_their_own_footprint_are_said_to_be(cx: &mut TestAppContext) {
    let mut design = example::design();
    let footprint = Arc::make_mut(&mut design.board.footprints).iter_mut().find(|f| {
        f.place.angle == 0.0 && f.pads.len() == 2 && f.pads[0].net != f.pads[1].net && f.pads[0].drill.is_none()
    });
    let footprint = Arc::make_mut(footprint.unwrap());
    let [first, second] = &mut footprint.pads[..] else {
        unreachable!("it has two");
    };
    let apart = (first.size.0 + second.size.0) / 2 + 50_000;
    second.at = Point::new(first.at.x + apart, first.at.y);
    let part = footprint.reference().to_owned();

    let (reader, ..) = tools_for(design, cx);
    let given = json!({ "of": "board", "kind": "copper clearance", "about": part });
    let text = reader.call("run_checks", &given).unwrap();
    let own: Vec<&str> = text
        .lines()
        .filter(|line| line.contains(&format!("in the footprint of {part} itself")))
        .collect();
    assert_eq!(own.len(), 1, "{text}");
    assert!(own[0].contains("0.05"), "{text}");
}
