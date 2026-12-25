//! What nobody means to do, and does all the same: undoing, deleting and going elsewhere while something is drawn.

use super::*;

fn begin_a_wire(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    press(cx, "p w");
    click(view, cx, (63.5, 63.5));
    click(view, cx, (76.2, 63.5));
    hover(view, cx, (88.9, 66.04));
}

fn nothing_is_begun(view: &Entity<Workspace>, cx: &VisualTestContext) {
    view.read_with(cx, |this, _| assert!(!this.sheet_tools.is_busy() && !this.in_hand()));
}

#[gpui::test]
fn undo_while_drawing_gives_up_the_wire_and_nothing_else(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "right");
    let before = sheet(&view, cx);
    begin_a_wire(&view, cx);
    run(&view, cx, "undo");
    nothing_is_begun(&view, cx);
    assert_eq!(
        (sheet(&view, cx).wires.len(), steps(&view, cx)),
        (before.wires.len(), 1)
    );
    run(&view, cx, "undo");
    assert_eq!(steps(&view, cx), 0);
}

#[gpui::test]
fn undo_during_a_drag_puts_it_back(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = symbols(&view, cx);
    drag(&view, cx, &[(50.8, 66.04), (55., 66.04), (63.5, 66.04)], NONE);
    run(&view, cx, "undo");
    let_go(cx);
    nothing_is_begun(&view, cx);
    assert_eq!((symbols(&view, cx), steps(&view, cx)), (before, 0));
}

#[gpui::test]
fn delete_while_drawing_takes_back_a_corner(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    let before = sheet(&view, cx);
    begin_a_wire(&view, cx);
    press(cx, "delete");
    view.read_with(cx, |this, _| assert!(this.sheet_tools.is_busy()));
    press(cx, "delete");
    nothing_is_begun(&view, cx);
    // What was selected before the tool was taken is not deleted by one too many.
    press(cx, "delete");
    assert_eq!(sheet(&view, cx).symbols, before.symbols);
}

#[gpui::test]
fn going_to_another_sheet_leaves_nothing_behind(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    begin_a_wire(&view, cx);
    view.update(cx, |this, cx| this.set_sheet(1, cx));
    settle(&view, cx);
    nothing_is_begun(&view, cx);
    assert_eq!(steps(&view, cx), 0);
    // The tool goes on there.
    press(cx, "enter");
    click(&view, cx, (50.8, 50.8));
    view.read_with(cx, |this, _| assert!(this.tool == "wire" && this.sheet_tools.is_busy()));
    view.update(cx, |this, cx| this.set_view(View::Board, cx));
    nothing_is_begun(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
}

#[gpui::test]
fn a_part_in_hand_goes_when_another_tool_is_taken(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 50.8));
    hover(&view, cx, (76.2, 64.77));
    take_a_resistor(&view, cx);
    press(cx, "p w");
    nothing_is_begun(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.tool, "wire"));
    assert_eq!((symbols(&view, cx).len(), steps(&view, cx)), (4, 0));
    press(cx, "escape");
    take_a_resistor(&view, cx);
    view.update(cx, |this, cx| this.set_sheet(1, cx));
    nothing_is_begun(&view, cx);
    all_has_caught_up(&view, cx);
}
