//! Parts placed by what the circuit needs, chosen in the popover and landed as one step to undo.

use ecad_model::{MM, Placement};

use super::{copper_jobs::press, *};
use crate::{autoplacing::Scope, layout::TableTab};

fn places(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Placement> {
    let parts = |this: &Workspace| this.design.board.footprints.iter().map(|part| part.place).collect();
    view.read_with(cx, |this, _| parts(this))
}

#[gpui::test]
fn selected_parts_are_placed_as_one_step(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = places(&view, cx);
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![0, 1]), false, cx));
    run(&view, cx, "autoplace");
    view.read_with(cx, |this, _| assert_eq!(this.autoplacing.scope, Scope::Selected));
    press(cx, "autoplacenow");
    cx.run_until_parked();
    let said = said(&view, cx);
    assert!(said.starts_with("Placed 1 part."), "the other one is locked: {said}");
    let after = places(&view, cx);
    let moved: Vec<usize> = (0..after.len()).filter(|&n| after[n] != before[n]).collect();
    assert!(
        !moved.is_empty() && moved.iter().all(|n| [0, 1].contains(n)),
        "{moved:?}"
    );
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Parts(vec![0, 1]));
        let is_missed = this.missed_layout_needs().is_some_and(|missed| missed > 0);
        assert_eq!(
            this.settings.layout.dock == Some(TableTab::Needs),
            is_missed,
            "the list opens when it has news"
        );
    });
    run(&view, cx, "undo");
    assert_eq!(places(&view, cx), before);
}

#[gpui::test]
fn nothing_off_the_board_is_said(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| this.select(Selection::Nothing, false, cx));
    run(&view, cx, "autoplace");
    view.read_with(cx, |this, _| assert_eq!(this.autoplacing.scope, Scope::Beside));
    press(cx, "autoplacenow");
    cx.run_until_parked();
    assert_eq!(
        said(&view, cx),
        "No parts off the board. Choose the ones to place again."
    );
}

#[gpui::test]
fn layouts_are_compared_unless_that_is_unticked(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let is_first_only = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.autoplacing.first_only);
    run(&view, cx, "autoplace");
    assert!(!is_first_only(cx));
    press(cx, "autocompare");
    assert!(is_first_only(cx));
    view.update(cx, |this, cx| {
        this.autoplacing.scope = Scope::Selected;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("autocompare").is_none(),
        "a few parts are placed at once"
    );
}

#[gpui::test]
fn stopping_leaves_the_parts_where_they_were(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    let before = places(&view, cx);
    view.update(cx, |this, cx| {
        this.autoplacing.scope = Scope::All;
        this.autoplace(cx);
        let why = this.why_not_act();
        assert_eq!(
            why.as_deref(),
            Some("Already placing parts. Click the status bar to stop.")
        );
        this.stop_action(cx);
    });
    cx.run_until_parked();
    assert_eq!(places(&view, cx), before);
}

#[test]
fn the_room_between_parts_has_bounds() {
    let mut chosen = crate::autoplacing::Autoplacing::default();
    assert!(chosen.set_room(20 * MM).is_ok() && chosen.set_room(20 * MM + 1).is_err());
    assert!(chosen.set_room(-1).is_err());
    assert_eq!(chosen.room, 20 * MM);
}
