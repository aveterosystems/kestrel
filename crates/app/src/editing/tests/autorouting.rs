//! Whole nets routed at once, chosen in the popover and laid as one step to undo.

use super::{copper_jobs::press, refilling::nudge, *};

fn missing(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.connections.as_ref().unwrap().missing)
}

fn tracks(view: &Entity<Workspace>, cx: &VisualTestContext) -> usize {
    view.read_with(cx, |this, _| this.design.board.tracks.len())
}

#[gpui::test]
fn open_nets_are_routed_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let (before, open) = (tracks(&view, cx), missing(&view, cx));
    assert!(open > 0);
    run(&view, cx, "auto");
    press(cx, "autoroutenow");
    cx.run_until_parked();
    let said = said(&view, cx);
    assert!(said.starts_with("Routed "), "{said}");
    assert!(missing(&view, cx) < open && tracks(&view, cx) > before);
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Nothing));
    run(&view, cx, "undo");
    assert_eq!((tracks(&view, cx), missing(&view, cx)), (before, open));
}

#[gpui::test]
fn stopping_leaves_the_board_as_it_was(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = tracks(&view, cx);
    view.update(cx, |this, cx| {
        this.autoroute(cx);
        let why = this.why_not_act();
        assert_eq!(
            why.as_deref(),
            Some("Already routing nets. Click the status bar to stop.")
        );
        this.stop_action(cx);
        assert_eq!(this.why_not_act(), None);
    });
    cx.run_until_parked();
    assert_eq!(tracks(&view, cx), before);
    assert_eq!(said(&view, cx), "Stopped. Nothing was changed.");
}

#[gpui::test]
fn nothing_is_laid_on_a_board_that_changed_meanwhile(cx: &mut TestAppContext) {
    let file = super::refilling::with_area();
    let (view, cx) = window(&file, cx);
    let before = tracks(&view, cx);
    view.update(cx, |this, cx| this.autoroute(cx));
    nudge(&view, cx);
    cx.run_until_parked();
    assert_eq!(tracks(&view, cx), before);
    assert_eq!(said(&view, cx), "The board changed in the meantime. Try again.");
}
