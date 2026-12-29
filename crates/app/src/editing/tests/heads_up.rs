//! The display in the corner of the board while a track is laid, and what it leaves to the note at the pointer.

use super::{pairs_and_tuning::with_pair, refilling::with_area, *};

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn hover(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

/// Whether the display is there, and whether the note at the pointer is.
fn shown(view: &Entity<Workspace>, cx: &VisualTestContext) -> (bool, bool) {
    view.read_with(cx, |this, _| (this.heads_up().is_some(), this.routing_note().is_some()))
}

fn has_gauge(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("length gauge").is_some()
}

#[gpui::test]
fn it_shows_while_a_track_is_laid_in_place_of_the_note(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    assert_eq!(shown(&view, cx), (false, false));
    click(&view, cx, 121., 110.);
    hover(&view, cx, 125., 108.);
    assert_eq!(
        shown(&view, cx),
        (true, false),
        "nothing needs attention at the pointer"
    );
    assert!(!has_gauge(cx), "no rule asks for a length");
    // A via to come is said where it goes.
    press(cx, "-");
    assert_eq!(shown(&view, cx), (true, true));
    press(cx, "-");
    view.update(cx, |this, cx| {
        this.choose_routing(cx, |choices| choices.hide_heads_up = true)
    });
    assert_eq!(shown(&view, cx), (false, true), "the note says it all again");
    press(cx, "escape escape");
    assert_eq!(shown(&view, cx), (false, false));
}

#[gpui::test]
fn the_gauge_shows_where_a_rule_asks_for_a_length(cx: &mut TestAppContext) {
    let file = with_area();
    let rules = r#"(version 1)
(rule long (condition "A.NetName == 'OUT'") (constraint length (min 10mm) (max 20mm)))
"#;
    fs::write(file.0.join("small.kicad_dru"), rules).unwrap();
    let (view, cx) = window(&file, cx);
    all_has_caught_up(&view, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 125., 108.);
    assert!(has_gauge(cx));
    view.update(cx, |this, cx| {
        this.choose_routing(cx, |choices| choices.hide_gauge = true)
    });
    cx.run_until_parked();
    assert!(!has_gauge(cx));
    assert!(shown(&view, cx).0);
}

#[gpui::test]
fn it_shows_for_a_pair(cx: &mut TestAppContext) {
    let file = with_pair();
    let (view, cx) = window(&file, cx);
    press(cx, "p i");
    click(&view, cx, 109.175, 100.);
    assert!(shown(&view, cx).0, "{}", said(&view, cx));
    let lit = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.lit_nets().len());
    assert_eq!(lit(cx), 2, "both halves are lit");
    press(cx, "escape");
    assert_eq!(lit(cx), 0);
}

#[gpui::test]
fn it_steps_out_of_the_way_of_the_pointer(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    let pane = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
    let mut lies_at_the_top = |x: f32, y: f32| {
        cx.simulate_mouse_move(point(px(pane.x + x), px(pane.y + y)), None, NONE);
        cx.run_until_parked();
        let lies = cx.debug_bounds("heads-up display").unwrap();
        assert!(!lies.contains(&point(px(pane.x + x), px(pane.y + y))));
        lies.origin.y < px(pane.y + pane.h / 2.)
    };
    assert!(lies_at_the_top(pane.w - 40., 100.));
    assert!(!lies_at_the_top(100., 100.));
    assert!(
        lies_at_the_top(100., pane.h - 60.),
        "it is back once the pointer has left"
    );
}
