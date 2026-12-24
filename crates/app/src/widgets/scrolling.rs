//! Scroll bars, and bringing what has the keyboard into view.

use gpui::{
    Div, IntoElement, ParentElement, Pixels, Point, ScrollHandle, Stateful, StatefulInteractiveElement, Styled, canvas,
    px,
};

/// Asks what it scrolls in to show its parent once the keyboard gets there. The clear text
/// background is how the parent says so, as GPUI tells children nothing else of it.
pub(super) fn asks_for_sight() -> impl IntoElement {
    canvas(
        |b, window, _| {
            if window.text_style().background_color.is_some() {
                window.request_autoscroll(b);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Fills something that scrolls, and moves it when the keyboard goes to a control out of sight.
pub(crate) fn follows(outer: Stateful<Div>, scroll: &ScrollHandle, body: impl IntoElement) -> Stateful<Div> {
    let own = scroll.clone();
    let drop_older = canvas(|_, window, _| _ = window.take_autoscroll(), |_, _, _, _| {});
    let follow = canvas(
        move |_, window, cx| {
            let last = window.use_keyed_state("in sight", cx, |_, _| None::<Point<Pixels>>);
            let wanted = window.take_autoscroll();
            let (room, at, most) = (own.bounds(), own.offset(), own.max_offset());
            let place = wanted.map(|b| b.origin - at);
            // Only on the way there, so that the wheel can still take it out of sight.
            if place == *last.read(cx) {
                return;
            }
            last.update(cx, |l, _| *l = place);
            let Some(b) = wanted else { return };
            let edge = px(8.);
            let by = |low: Pixels, high: Pixels, first: Pixels, end: Pixels| {
                if low < first {
                    first - low + edge
                } else if high > end {
                    end - high - edge
                } else {
                    px(0.)
                }
            };
            let mut to = at;
            if most.x > px(0.) {
                to.x += by(b.left(), b.right(), room.left(), room.right());
            }
            if most.y > px(0.) {
                to.y += by(b.top(), b.bottom(), room.top(), room.bottom());
            }
            if to != at {
                own.set_offset(to);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    );
    outer
        .track_scroll(scroll)
        .child(drop_older.absolute())
        .child(body)
        .child(follow.absolute())
}
