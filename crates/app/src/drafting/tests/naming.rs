//! Labels and texts.

use super::*;

/// The labels of the sheet on show, in the order they were made.
fn labels(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(String, (f64, f64))> {
    let sheet = sheet(view, cx);
    let labels = sheet.labels.iter();
    labels.map(|l| (l.text.to_string(), millimetres(l.at))).collect()
}

fn a_wire(view: &Entity<Workspace>, cx: &mut VisualTestContext, y: f64) {
    press(cx, "p w");
    click(view, cx, (63.5, y));
    hover(view, cx, (88.9, y));
    press(cx, "enter");
}

#[gpui::test]
fn the_number_of_a_label_counts_up(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    for y in [62.23, 64.77, 67.31] {
        a_wire(&view, cx, y);
    }
    press(cx, "p n");
    click(&view, cx, (95., 66.04));
    assert_eq!(said(&view, cx), "Click a wire to label it.");
    click(&view, cx, (76.2, 62.23));
    enter(cx, "D0");
    click(&view, cx, (76.2, 64.77));
    // Between the wires there is nothing to name.
    click(&view, cx, (95., 66.04));
    // Tab gives another name to the one in hand.
    hover(&view, cx, (76.2, 67.31));
    press(cx, "tab");
    enter(cx, "RESET");
    click(&view, cx, (76.2, 67.31));
    press(cx, "escape escape");
    let new = labels(&view, cx).split_off(1);
    let at = |name: &str, y| (name.to_owned(), (76.2, y));
    assert_eq!(new, [at("D0", 62.23), at("D1", 64.77), at("RESET", 67.31)]);
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
    assert_eq!(steps(&view, cx), 6);
    run(&view, cx, "undo");
    assert_eq!(labels(&view, cx).len(), 3);
    all_has_caught_up(&view, cx);
}

#[gpui::test]
fn escape_closes_the_box_and_leaves_no_label(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    press(cx, "p n");
    click(&view, cx, (76.2, 58.42));
    cx.simulate_input("ABC");
    press(cx, "escape");
    assert_eq!((labels(&view, cx).len(), steps(&view, cx)), (1, 0));
    view.read_with(cx, |this, _| {
        assert!(this.tool == "label" && !this.sheet_tools.is_busy())
    });
    // The keys go to the drawing again.
    press(cx, "p w");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "wire"));
}

#[gpui::test]
fn a_double_click_renames_the_net(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    double_click(&view, cx, (64.5, 57.6));
    enter(cx, "SENSE");
    assert_eq!(said(&view, cx), "Renamed to SENSE.");
    assert_eq!(joined(&view, cx, "SENSE"), ["C1.1", "R1.2", "R2.1"]);
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
}

#[gpui::test]
fn global_labels_join_what_is_apart(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    a_wire(&view, cx, 64.77);
    run(&view, cx, "global");
    click(&view, cx, (88.9, 64.77));
    enter(cx, "SDA");
    click(&view, cx, (76.2, 58.42));
    press(cx, "escape escape");
    let sheet = sheet(&view, cx);
    let new = &sheet.labels[1];
    assert_eq!(
        (new.angle, new.style.h),
        (0., ecad_model::HAlign::Left),
        "it points away from the wire"
    );
    // A global name counts for more than a plain one.
    assert_eq!(joined(&view, cx, "SDA"), ["C1.1", "R1.2", "R2.1"]);
}

#[gpui::test]
fn a_text_stands_where_it_was_clicked(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    run(&view, cx, "note");
    click(&view, cx, (76.2, 66.04));
    enter(cx, "Keep short");
    let texts = sheet(&view, cx).texts.clone();
    assert_eq!(
        (&*texts[0].text, millimetres(texts[0].at)),
        ("Keep short", (76.2, 66.04))
    );
    run(&view, cx, "undo");
    assert!(sheet(&view, cx).texts.is_empty());
}
