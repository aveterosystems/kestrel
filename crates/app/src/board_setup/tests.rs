use gpui::{Modifiers, TestAppContext, px, size};

use super::{PAGES, SetupPage};
use crate::{
    example,
    workspace::tests::{ALL, open},
};

#[gpui::test]
fn the_window_opens_on_what_was_asked_for_and_every_page_can_be_seen(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    for (command, page) in [
        ("classes", SetupPage::Classes),
        ("setup", SetupPage::Classes),
        ("stack", SetupPage::Stack),
    ] {
        view.update_in(cx, |this, window, cx| this.run(command, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("setup").is_some(), "{command} opens it");
        view.update(cx, |this, _| assert_eq!(this.setup_page, page, "{command}"));
    }
    for (page, name) in PAGES {
        let at = cx.debug_bounds(name).expect("it is listed").center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        view.update(cx, |this, _| assert_eq!(this.setup_page, page));
    }
    cx.simulate_keystrokes("escape");
    view.update(cx, |this, _| {
        assert!(this.overlay.as_ref().is_none_or(|open| open.closing.is_some()));
    });
}

#[gpui::test]
fn figures_are_typed_on_the_drawing_of_test_points(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Testing), window, cx)
    });
    cx.run_until_parked();
    let at = cx.debug_bounds("Spacing").expect("it is on the drawing").center();
    cx.simulate_click(at, Modifiers::default());
    let mut spacing = |typed: &str| {
        cx.simulate_keystrokes(ALL);
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            (
                this.design.board.test_points.spacing,
                this.testing_page.boxes.first_wrong().is_some(),
            )
        })
    };
    assert_eq!(spacing("1.8"), (1_800_000, false));
    assert_eq!(spacing("-1"), (1_800_000, true), "it is refused and says why");
    assert_eq!(spacing("2"), (2_000_000, false));
    // Undo keeps to the page, which stays open.
    for spacing in [1_800_000, 2_540_000, 2_540_000] {
        view.update_in(cx, |this, window, cx| this.run("undo", window, cx));
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(this.shows_setup());
            assert_eq!(this.design.board.test_points.spacing, spacing);
        });
    }
}
