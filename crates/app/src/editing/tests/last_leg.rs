//! The leg that stays on the pointer when the one before it is laid.

use super::{
    laying::{count, hover, is_under_way, press},
    refilling::with_area,
    *,
};

/// How many tracks the next click lays with those before it, and how many stay on the pointer.
fn laid_and_ahead(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize) {
    view.read_with(cx, |this, _| {
        let laying = this.laying().unwrap();
        (laying.tracks.len() + laying.coming.len(), laying.ahead.len())
    })
}

#[gpui::test]
fn the_last_leg_stays_on_the_pointer(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 127., 112.);
    assert_eq!(laid_and_ahead(&view, cx), (1, 1));
    click(&view, cx, 127., 112.);
    // Only the first leg is laid, and the other can still go elsewhere.
    hover(&view, cx, 121., 110.);
    press(cx, "escape");
    assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((4, 2), false));
    press(cx, "ctrl-z");

    // A second click at the same place lays the rest, and so does Enter.
    for last in ["click", "enter"] {
        click(&view, cx, 121., 110.);
        click(&view, cx, 127., 112.);
        assert_eq!(
            laid_and_ahead(&view, cx),
            (2, 0),
            "a lone leg is laid by the next click"
        );
        if last == "click" {
            click(&view, cx, 127., 112.);
            press(cx, "escape");
        } else {
            press(cx, "enter");
        }
        assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((5, 2), false), "{last}");
        press(cx, "ctrl-z");
    }
}

#[gpui::test]
fn a_click_lays_all_of_it_when_that_is_chosen(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| {
        this.choose_routing(cx, |choices| choices.lay_last_leg = true)
    });
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 127., 112.);
    assert_eq!(laid_and_ahead(&view, cx), (2, 0));
    click(&view, cx, 127., 112.);
    press(cx, "escape");
    assert_eq!(count(&view, cx), (5, 2));
}
