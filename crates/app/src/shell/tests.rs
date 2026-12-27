use std::time::Duration;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

use crate::{example, layout::Panel, workspace::tests::open};

/// The buttons at the right of the toolbar stay where they are in every view, and each drawing has its own bar.
#[gpui::test]
fn the_toolbar_keeps_its_place_and_every_drawing_has_a_bar(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let mut places = vec![];
    for (id, bars) in [
        ("vboard", &["fit 1"][..]),
        ("vsch", &["fit 0"]),
        ("vsplit", &["fit 0", "fit 1"]),
        ("simdrop", &["fit 1"]),
    ] {
        view.update_in(cx, |this, window, cx| this.run(id, window, cx));
        cx.run_until_parked();
        places.push(cx.debug_bounds("checks").expect("the checks button shows"));
        for bar in bars {
            assert!(cx.debug_bounds(bar).is_some(), "{id} has no {bar}");
        }
    }
    assert!(places.windows(2).all(|w| w[0] == w[1]), "{places:?}");
}

/// The lists of parts and nets are in the same place in every view.
#[gpui::test]
fn the_lists_are_in_the_same_place_in_every_view(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let mut places = vec![];
    for id in ["vboard", "vsch", "vsplit"] {
        view.update_in(cx, |this, window, cx| this.run(id, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("browse search").is_some(), "{id}");
        places.push(view.read_with(cx, |this, _| this.frame.panel(Panel::Browse)));
    }
    assert!(
        places[0].is_some() && places.windows(2).all(|w| w[0] == w[1]),
        "{places:?}"
    );
}

/// Taking up a tool leaves every tool where it was, and the tools follow the drawing that is worked on.
#[gpui::test]
fn no_tool_moves_when_another_is_taken_up(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let mut places = vec![];
    for id in ["vboard", "route", "zone", "measure", "select"] {
        view.update_in(cx, |this, window, cx| this.run(id, window, cx));
        cx.run_until_parked();
        places.push(cx.debug_bounds("tool measure").expect("the measure tool shows"));
    }
    assert!(places.windows(2).all(|w| w[0] == w[1]), "{places:?}");
    view.update_in(cx, |this, window, cx| this.run("vsch", window, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("tool wire").is_some() && cx.debug_bounds("tool route").is_none());
}

/// Neither the keys that can follow another nor a message cover the layers or the table under the drawing.
#[gpui::test]
fn what_is_said_stays_above_the_foot_of_the_drawing(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    for id in ["vboard", "sidebottom"] {
        view.update_in(cx, |this, window, cx| this.run(id, window, cx));
        cx.simulate_keystrokes("x");
        cx.run_until_parked();
        let keys = cx.debug_bounds("keys that follow").expect("the keys show");
        let (end, stage) = view.read_with(cx, |this, _| (this.frame.panes[1].bottom(), this.frame.stage));
        assert!(f32::from(keys.bottom()) <= end, "{id}: {keys:?} below {end}");
        assert_eq!(f32::from(keys.center().x).round(), (stage.x + stage.w / 2.).round());
        cx.simulate_keystrokes("escape");
    }
}

/// A long message goes over several lines, all of them in the window.
#[gpui::test]
fn a_long_message_stays_in_the_window(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    view.update(cx, |this, cx| {
        this.flash("Routed 64 connections: 464.8 mm, 29 vias. ".repeat(8), cx)
    });
    cx.run_until_parked();
    let toast = cx.debug_bounds("toast").unwrap();
    let window = cx.update(|window, _| window.viewport_size());
    assert!(toast.left() > gpui::px(0.) && toast.right() < window.width, "{toast:?}");
    assert!(toast.size.height > gpui::px(60.), "{toast:?}");
}

/// Tools of a kind share a button. It holds the one used last, and its arrow or holding it down opens the rest.
#[gpui::test]
fn a_button_holds_the_tool_used_last(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    view.update_in(cx, |this, window, cx| this.run("vboard", window, cx));
    cx.run_until_parked();
    let press = |cx: &mut VisualTestContext, what: &'static str, held: u64| {
        let at = cx.debug_bounds(what).unwrap_or_else(|| panic!("no {what}")).center();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(held));
        cx.run_until_parked();
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    };
    let tool = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.tool);
    press(cx, "tool route", 0);
    assert_eq!(tool(cx), "route");
    press(cx, "more route", 0);
    press(cx, "line Differential pair", 0);
    assert_eq!(tool(cx), "pair");
    press(cx, "tool select", 0);
    assert_eq!(tool(cx), "select");
    press(cx, "tool route", 0);
    assert_eq!(tool(cx), "pair");
    // Holding it opens the rest, and letting go then chooses nothing.
    press(cx, "tool zone", 400);
    assert_eq!(tool(cx), "pair");
    press(cx, "line Keep-out", 0);
    assert_eq!(tool(cx), "keepout");
    press(cx, "more route", 0);
    press(cx, "line Track", 0);
    press(cx, "tool select", 0);
    press(cx, "tool route", 0);
    assert_eq!(tool(cx), "route");
    // A click that ends soon never opens it later.
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(cx.debug_bounds("line Track").is_none());
}
