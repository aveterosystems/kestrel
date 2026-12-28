//! Putting a frame with a title and notes around parts, by its command.

use ecad_model::ShapeKind;

use super::*;

/// What the texts on the sheet say, and how many frames there are.
fn drawn(view: &Entity<Workspace>, cx: &VisualTestContext) -> (Vec<String>, usize) {
    let sheet = sheet(view, cx);
    let frames = sheet
        .shapes
        .iter()
        .filter(|shape| matches!(shape.kind, ShapeKind::Rect { .. }));
    let words = sheet.texts.iter().map(|text| text.text.to_string());
    (words.collect(), frames.count())
}

#[gpui::test]
fn parts_are_framed_as_a_block_and_the_block_is_named_anew(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let (before, done) = (drawn(&view, cx), steps(&view, cx));
    run(&view, cx, "frameblock");
    assert_eq!(said(&view, cx), "Select something in the schematic first.");

    run(&view, cx, "all");
    run(&view, cx, "frameblock");
    cx.simulate_input("Divider");
    press(cx, "shift-enter");
    enter(cx, "Halves 3.3 V");
    let (words, frames) = drawn(&view, cx);
    assert_eq!(frames, before.1 + 1, "{}", said(&view, cx));
    assert!(words.contains(&"Divider".into()) && words.contains(&"Halves 3.3 V".into()));
    assert_eq!(steps(&view, cx), done + 1);

    // One part of it is enough to change it, and Enter alone changes nothing.
    press(cx, "escape escape");
    click(&view, cx, (50.8, 50.8));
    run(&view, cx, "frameblock");
    press(cx, "enter");
    assert_eq!(steps(&view, cx), done + 1);
    run(&view, cx, "frameblock");
    enter(cx, "Half the supply");
    let (words, frames) = drawn(&view, cx);
    assert_eq!(frames, before.1 + 1);
    assert!(words.contains(&"Half the supply".into()) && !words.contains(&"Halves 3.3 V".into()));

    run(&view, cx, "undo");
    run(&view, cx, "undo");
    assert_eq!(drawn(&view, cx), before);
}

#[gpui::test]
fn the_box_stays_when_a_frame_has_no_room(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let done = steps(&view, cx);
    click(&view, cx, (50.8, 50.8));
    run(&view, cx, "frameblock");
    enter(cx, "One");
    assert!(
        said(&view, cx).starts_with("The frame would cut through something."),
        "{}",
        said(&view, cx)
    );
    assert_eq!(steps(&view, cx), done);
    view.read_with(cx, |this, _| assert!(this.sheet_tools.is_busy()));
}
