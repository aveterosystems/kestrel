//! Signal checks: switched on and set on their page of the board setup, kept in the project's own file, and undone.

use ecad_model::SignalChecks;

use super::*;
use crate::{design::project_file::beside, editing::Then, workspace::tests::ALL};

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn type_in(cx: &mut VisualTestContext, words: &str) {
    cx.simulate_keystrokes(ALL);
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn checks(view: &Entity<Workspace>, cx: &VisualTestContext) -> SignalChecks {
    view.read_with(cx, |this, _| (*this.design.board.signal_checks).clone())
}

#[gpui::test]
fn checks_are_switched_on_set_kept_beside_the_board_and_undone(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    run(&view, cx, "crosstalk");
    assert_eq!(checks(&view, cx), SignalChecks::default(), "all off as in KiCad");
    assert!(cx.debug_bounds("setup").is_some(), "the command opens the board setup");
    view.read_with(cx, |this, _| {
        assert_eq!(this.setup_page, crate::board_setup::SetupPage::Signals)
    });
    let class = view.read_with(cx, |this, _| this.design.board.classes[0].name.clone());
    // Names on show are looked up for good.
    press(cx, format!("class {class}").leak());
    // The figure of the check is on its drawing, further down.
    view.update(cx, |this, cx| {
        this.scroll("setup").set_offset(gpui::point(px(0.), px(-420.)));
        cx.notify();
    });
    cx.run_until_parked();
    press(cx, "crosstalk");
    let on = checks(&view, cx);
    assert!(on.crosstalk && on.classes == [class.clone()] && on.is_on(), "{on:?}");
    press(cx, "Limit");
    type_in(cx, "2.5 %");
    assert_eq!(checks(&view, cx).crosstalk_limit, 0.025);
    // A limit no board can have is refused and changes nothing.
    type_in(cx, "80");
    assert_eq!(checks(&view, cx).crosstalk_limit, 0.025);
    run(&view, cx, "undo");
    assert_eq!(checks(&view, cx), on);
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    assert!(
        fs::read_to_string(beside(&file.path()))
            .unwrap()
            .contains("signal_checks")
    );
    assert_eq!(*open_design(&file.path()).unwrap().board.signal_checks, on);
}
