//! Steps back and forth. The schematic and the board each have their own.

use super::*;

#[gpui::test]
fn undo_while_dragging_first_puts_it_back(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "right");
    drag(&view, cx, &[(52.07, 66.04), (60., 66.04), (76.2, 66.04)], NONE);
    run(&view, cx, "undo");
    let_go(cx);
    assert_eq!(place_of(&view, cx, "R2"), (50.8, 66.04));
    run(&view, cx, "redo");
    assert_eq!(place_of(&view, cx, "R2"), (52.07, 66.04));
}

#[gpui::test]
fn the_board_and_the_schematic_do_not_mix(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    let go = |cx: &mut VisualTestContext, on: View| view.update(cx, |this, cx| this.set_view(on, cx));
    let part = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            this.design.board.footprints[this.design.facts.part_of["U4"]].place.at
        })
    };
    view.update(cx, |this, cx| this.select_named(Some("U4".into()), cx));
    go(cx, View::Board);
    let was = part(cx);
    run(&view, cx, "rotate");
    view.update(cx, |this, cx| {
        assert!(this.nudge_key("Right", cx));
    });
    let moved = part(cx);
    assert_ne!(was, moved, "{:?}", view.read_with(cx, |this, _| this.selection.clone()));
    go(cx, View::Schematic);
    assert!(view.read_with(cx, |this, _| this.why_not("undo").is_some()));
    view.update(cx, |this, cx| {
        assert!(this.nudge_on_sheet("Right", cx));
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.command_title("undo"), "Undo move");
        assert_eq!(this.editing.history().depth(), 2);
    });
    run(&view, cx, "undo");
    assert_eq!(part(cx), moved);
    go(cx, View::Board);
    run(&view, cx, "undo");
    assert_eq!(part(cx), was);
    view.read_with(cx, |this, _| assert!(this.drafting.history().to_redo().is_some()));
}

#[gpui::test]
fn the_list_of_steps_is_that_of_the_schematic(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    let before = symbols(&view, cx);
    click(&view, cx, (50.8, 66.04));
    press(cx, "space");
    press(cx, "delete");
    view.update(cx, |this, cx| {
        assert_eq!(
            this.drafting.history().labels().collect::<Vec<_>>(),
            ["Rotate", "Delete"]
        );
        this.go_to_step(0, cx);
    });
    cx.run_until_parked();
    assert_eq!(symbols(&view, cx), before);
    view.update(cx, |this, cx| this.go_to_step(2, cx));
    assert_eq!(symbols(&view, cx).len(), 3);
}
