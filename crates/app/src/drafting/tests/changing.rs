//! Copying, pasting, duplicating and deleting.

use super::*;

#[gpui::test]
fn a_pasted_part_gets_the_next_number(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    run(&view, cx, "copy");
    assert!(said(&view, cx).starts_with("Copied R2. "));
    run(&view, cx, "paste");
    hover(&view, cx, (76.4, 90.));
    press(cx, "space");
    click(&view, cx, (76.4, 88.9));
    assert_eq!(place_of(&view, cx, "R3"), (76.2, 88.9));
    assert!(said(&view, cx).starts_with("Placed R3. "));
    assert_eq!(selected(&view, cx).len(), 1);
    all_has_caught_up(&view, cx);
    run(&view, cx, "undo");
    assert_eq!(symbols(&view, cx).len(), 4);
}

#[gpui::test]
fn cut_and_paste_keeps_the_name(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    run(&view, cx, "cut");
    assert_eq!(symbols(&view, cx).len(), 3);
    view.update(cx, |this, cx| this.set_sheet(1, cx));
    settle(&view, cx);
    run(&view, cx, "paste");
    hover(&view, cx, (54., 54.));
    click(&view, cx, (55.88, 54.61));
    assert_eq!(place_of(&view, cx, "R2"), (55.88, 54.61));
    // A step back that was made on the other sheet goes there.
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    view.read_with(cx, |this, _| assert_eq!(this.sheet, 0));
    assert_eq!(place_of(&view, cx, "R2"), (50.8, 66.04));
}

#[gpui::test]
fn deleting_leaves_the_rest_joined_as_it_was(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "delete");
    assert_eq!(said(&view, cx), "Deleted R2.");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2"]);
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Nothing);
        assert!(!this.design.facts.part_of.contains_key("R2"));
    });
    run(&view, cx, "undo");
    assert_eq!(joined(&view, cx, "MID"), ["C1.1", "R1.2", "R2.1"]);
    assert_eq!(selected(&view, cx).len(), 1, "what is back is selected");
    run(&view, cx, "redo");
    assert_eq!(symbols(&view, cx).len(), 3);
}

#[gpui::test]
fn a_duplicate_follows_until_escape(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    run(&view, cx, "duplicate");
    hover(&view, cx, (90., 90.));
    press(cx, "escape");
    assert_eq!(symbols(&view, cx).len(), 4);
    view.read_with(cx, |this, _| assert_eq!(this.drafting.history().to_undo(), None));
}
