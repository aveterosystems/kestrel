//! The page of board limits, used with clicks and keys.

use ecad_edit::MakerLimits;
use ecad_model::{Limit, Limits};
use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::{
    board_setup::SetupPage,
    editing::Then,
    net_classes::tests::{Project, press, run, said},
    workspace::{Workspace, tests::ALL},
};

fn type_in(cx: &mut VisualTestContext, words: &str) {
    cx.simulate_keystrokes(ALL);
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn limits(view: &Entity<Workspace>, cx: &VisualTestContext) -> Limits {
    view.read_with(cx, |this, _| (*this.design.board.limits).clone())
}

fn open(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Limits), window, cx)
    });
    cx.run_until_parked();
}

#[gpui::test]
fn limits_are_typed_refused_cleared_undone_and_saved(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    open(&view, cx);
    press(cx, "limit Hole");
    type_in(cx, "0.2");
    assert_eq!(limits(&view, cx).hole, Some(200_000));
    for wrong in ["-1", "11", "wide"] {
        type_in(cx, wrong);
        assert_eq!(limits(&view, cx).hole, Some(200_000));
        view.read_with(cx, |this, _| {
            assert!(this.limits_page.boxes.first_wrong().is_some(), "{wrong}")
        });
    }
    press(cx, "limit Clearance");
    type_in(cx, "");
    assert_eq!(limits(&view, cx).clearance, None);
    run(&view, cx, "undo");
    assert_eq!(limits(&view, cx).clearance, Some(100_000));
    let words = |this: &Workspace, cx: &gpui::App| {
        this.limits_page
            .boxes
            .state(&Limit::Clearance)
            .read(cx)
            .value()
            .to_string()
    };
    view.read_with(cx, |this, cx| {
        assert_eq!(words(this, cx), "0.100", "the box follows, though it's still in use")
    });
    run(&view, cx, "undo");
    assert_eq!(limits(&view, cx).hole, None);
    run(&view, cx, "undo");
    assert_eq!(said(&view, cx), "No limit change to undo.");
    run(&view, cx, "redo");

    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    let saved = project.saved();
    assert!(saved.contains(r#""min_through_hole_diameter": 0.2"#), "{saved}");
    assert!(saved.contains(r#""untouched": [1, 2.50]"#), "{saved}");
}

#[gpui::test]
fn the_limits_of_a_maker_are_taken_from_the_menu(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    open(&view, cx);
    press(cx, "makers");
    press(cx, "line JLCPCB, clearance 0.1, track width 0.1, hole 0.2");
    let whose = |cx: &VisualTestContext| view.read_with(cx, |this, _| MakerLimits::on(&this.design.board));
    let (maker, others) = whose(cx).unwrap();
    assert_eq!((maker.name, others), ("JLCPCB", vec![]));
    view.read_with(cx, |this, _| assert!(this.shows_setup()));
    run(&view, cx, "undo");
    assert_eq!(limits(&view, cx).hole, None, "all of them are one step");
}
