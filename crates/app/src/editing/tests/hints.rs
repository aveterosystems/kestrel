//! The hint in the tool row is never cut mid-word in a window 1400 wide, whatever tool is in hand.

use ecad_edit::outline::ShapeTool;
use ecad_route::Mode;

use super::*;

/// Each sentence of the hint is either whole on the line or wholly off it.
fn hint_is_whole(cx: &mut VisualTestContext, what: &str) -> usize {
    cx.run_until_parked();
    let line = cx.debug_bounds("hint").unwrap_or_else(|| panic!("{what}: no hint row"));
    let mut shown = 0;
    for (i, name) in ["hint 0", "hint 1", "hint 2", "hint 3"].into_iter().enumerate() {
        let Some(sentence) = cx.debug_bounds(name) else {
            break;
        };
        let inside = sentence.right() <= line.right() && sentence.bottom() <= line.bottom();
        assert!(
            inside || sentence.top() >= line.bottom(),
            "{what}: sentence {i} is cut, {sentence:?} in {line:?}"
        );
        shown += usize::from(inside);
    }
    shown
}

#[gpui::test]
fn no_hint_is_cut_in_a_narrow_window(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    cx.simulate_resize(size(px(1400.), px(900.)));
    for tool in [
        "route",
        "pair",
        "multi",
        "tune",
        "via",
        "testpoint",
        "zone",
        "rulearea",
        "keepout",
        "outline",
        "text",
        "dim",
    ] {
        run(&view, cx, tool);
        hint_is_whole(cx, tool);
    }
    run(&view, cx, "measure");
    assert_eq!(hint_is_whole(cx, "measure"), 1, "a hint with room shows");
    run(&view, cx, "shape");
    for shape in ShapeTool::ALL {
        view.update(cx, |this, cx| this.choose_outline(cx, |c| c.shape = shape));
        hint_is_whole(cx, &format!("{shape:?}"));
    }
    run(&view, cx, "hole");
    view.update(cx, |this, cx| this.choose_outline(cx, |c| c.hole_drill = 2_500_000));
    view.update(cx, |this, cx| {
        this.choose_outline(cx, |c| c.hole_kind = ecad_edit::HoleKind::PlatedWithRing)
    });
    // With its longest choices beside it, the hole's hint is still short enough to show.
    assert_eq!(hint_is_whole(cx, "hole"), 1);
    run(&view, cx, "route");
    view.update(cx, |this, _| this.settings.routing.mode = Mode::Push);
    hint_is_whole(cx, "route, pushing aside");
    click(&view, cx, 121., 110.);
    view.read_with(cx, |this, _| assert!(this.routing.is_under_way()));
    hint_is_whole(cx, "route under way");
}

#[gpui::test]
fn no_choice_covers_the_buttons_at_the_end(cx: &mut TestAppContext) {
    let file = Copy::new();
    let (view, cx) = window(&file, cx);
    for wide in [1480., 1400., 1000.] {
        cx.simulate_resize(size(px(wide), px(900.)));
        for tool in ["route", "pair", "multi", "tune", "testpoint", "shape", "hole"] {
            run(&view, cx, tool);
            cx.run_until_parked();
            let choices = cx.debug_bounds("choices").expect("the choices show");
            let checks = cx.debug_bounds("checks").expect("the checks button shows");
            assert!(
                choices.size.width > px(100.) && choices.right() <= checks.left(),
                "{tool} at {wide}"
            );
        }
    }
}
