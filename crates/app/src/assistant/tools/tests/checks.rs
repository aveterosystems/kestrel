//! What is said of findings that nothing on the board can change, and of checks that are off.

use std::sync::Arc;

use ecad_assist::Tools;
use ecad_model::{Point, SignalChecks};
use gpui::TestAppContext;
use serde_json::json;

use super::{tools, tools_for};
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

#[gpui::test]
fn return_paths_are_said_to_be_unchecked_until_they_are_switched_on(cx: &mut TestAppContext) {
    let mut design = example::design();
    let mut text = |checks: SignalChecks| {
        design.board.signal_checks = Arc::new(checks);
        let (reader, ..) = tools_for(design.clone(), cx);
        reader.call("run_checks", &json!({ "of": "board" })).unwrap()
    };
    let off = text(SignalChecks::default());
    assert!(off.contains("not checked") && off.contains("- return paths"), "{off}");
    let on = SignalChecks {
        gaps: true,
        changes: true,
        classes: vec!["Default".into()],
        ..SignalChecks::default()
    };
    let on = text(on);
    assert!(!on.contains("- return paths"), "{on}");
}

#[gpui::test]
fn each_source_of_the_layout_needs_is_written_once(cx: &mut TestAppContext) {
    let (reader, ..) = tools(cx);
    let text = reader.call("read_layout_needs", &json!({})).unwrap();
    let (needs, sources) = text
        .split_once("\nSources, where none is given it's a rule of thumb:\n")
        .unwrap();
    let sources: Vec<&str> = sources.lines().collect();
    assert!(sources.len() > 1, "{text}");
    for (n, source) in sources.iter().enumerate() {
        let number = format!("[{}]", n + 1);
        let title = source.strip_prefix(&number).unwrap();
        assert!(needs.contains(&number), "{number} isn't used");
        assert!(!needs.contains(title) && !sources[n + 1..].iter().any(|other| other.ends_with(title)));
    }
}
