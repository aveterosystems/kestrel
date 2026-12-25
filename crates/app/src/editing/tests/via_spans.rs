//! Which layers vias may run between: said on the page of the stack, kept in the project's own file, and undone.

use std::time::Duration;

use ecad_edit::{Command, StackEdit};
use ecad_model::{LayerId, ViaSpan};

use super::*;
use crate::{board_setup::SetupPage, design::project_file::beside, editing::Then, workspace::tests::open};

/// The page with the table of via spans.
fn page<'a>(file: &Copy, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = window(file, cx);
    view.update_in(cx, |this, window, cx| {
        this.edit(&Command::Stack(StackEdit::Start), cx);
        this.open_setup(Some(SetupPage::Stack), window, cx);
    });
    cx.run_until_parked();
    press(cx, "Via spans");
    (view, cx)
}

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

/// As the command does it, which would close the page.
fn save(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
}

fn spans(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<(u8, u8, bool)> {
    view.read_with(cx, |this, _| {
        assert_eq!(this.design.board.spans, this.editing.history().board().spans);
        in_short(&this.design.board)
    })
}

fn in_short(board: &Board) -> Vec<(u8, u8, bool)> {
    let short = |span: &ViaSpan| (span.layers.0.0, span.layers.1.0, span.is_micro);
    board.spans.iter().map(short).collect()
}

#[gpui::test]
fn spans_are_added_removed_and_kept_beside_the_board(cx: &mut TestAppContext) {
    let file = Copy::new();
    let own = beside(&file.path());
    let (view, cx) = page(&file, cx);
    save(&view, cx);
    assert!(!own.exists(), "there is nothing to keep");
    assert_eq!(spans(&view, cx), []);
    let last = view.read_with(cx, |this, _| this.design.board.copper().last().unwrap().0);
    press(cx, "only spans");
    let limited = spans(&view, cx);
    assert_eq!(limited[0], (0, last, false));
    press(cx, "add span");
    let more = spans(&view, cx);
    assert_eq!(more.len(), limited.len() + 1);
    // Then it proposes the next, and an undo takes back that one alone.
    press(cx, "add span");
    assert_eq!(spans(&view, cx).len(), more.len() + 1);
    run(&view, cx, "undo");
    assert_eq!(spans(&view, cx), more);
    assert!(view.read_with(cx, |this, _| this.has_changes()));
    save(&view, cx);
    assert_eq!(in_short(&open_design(&file.path()).unwrap().board), more);

    press(cx, "remove span 1");
    assert_eq!(spans(&view, cx).len(), more.len() - 1);
    run(&view, cx, "undo");
    assert_eq!(spans(&view, cx), more);
    press(cx, "only spans");
    assert_eq!(spans(&view, cx), []);
    save(&view, cx);
    assert!(!fs::read_to_string(&own).unwrap().contains("via_spans"));
    assert_eq!(in_short(&open_design(&file.path()).unwrap().board), []);
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn spans_that_were_not_saved_come_back(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = page(&file, cx);
    press(cx, "add span");
    let before = spans(&view, cx);
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
    }
    view.update_in(cx, |_, window, _| window.remove_window());
    drop(view);
    cx.run_until_parked();
    assert!(!beside(&file.path()).exists());

    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.editing.recovery = Recovery::new(Some(file.recovery()));
        this.open_file(file.path(), window, cx);
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Restore");
    cx.run_until_parked();
    assert_eq!(spans(&view, cx), before);
    save(&view, cx);
    assert_eq!(in_short(&open_design(&file.path()).unwrap().board), before);
}

#[gpui::test]
fn spans_follow_when_layers_are_added(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = page(&file, cx);
    press(cx, "add span");
    let before = spans(&view, cx);
    view.update(cx, |this, cx| {
        let plan = ecad_edit::add_layers(&this.design.board, LayerId(0), true).unwrap();
        this.relayer(plan, crate::editing::relayer::ADD_LAYERS, cx);
    });
    cx.run_until_parked();
    let after = spans(&view, cx);
    assert_eq!(after.len(), before.len());
    assert_eq!(after[0].1, before[0].1 + 2);
    save(&view, cx);
    assert_eq!(in_short(&open_design(&file.path()).unwrap().board), after);
    run(&view, cx, "undo");
    assert_eq!(spans(&view, cx), before);
}
