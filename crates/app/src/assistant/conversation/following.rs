//! Where the conversation is scrolled to. A new question goes to the top, as the work on it has at least the height of
//! the panel. From there the view follows the end, until the user scrolls up.

use gpui::{Pixels, ScrollHandle, point, px};

/// So close to the end counts as being there.
const NEAR: Pixels = px(40.);

#[derive(Default)]
pub(in crate::assistant) struct Following {
    /// The user has scrolled up and not come back.
    is_free: bool,
}

impl Following {
    /// Goes to the end and stays there.
    pub(in crate::assistant) fn begin(&mut self, scroll: &ScrollHandle) {
        self.is_free = false;
        // At once, so that it counts as being there before it is drawn, and again when all that is new has its height.
        scroll.set_offset(point(px(0.), -scroll.max_offset().y));
        scroll.scroll_to_bottom();
    }

    /// There is more to see.
    pub(in crate::assistant) fn grown(&mut self, scroll: &ScrollHandle) {
        // The scroll bar and the keyboard move it as well, without a word.
        self.is_free |= !is_near(scroll);
        if !self.is_free {
            scroll.scroll_to_bottom();
        }
    }

    /// The wheel has moved it by this much, up being more than nothing.
    pub(super) fn wheeled(&mut self, by: Pixels, scroll: &ScrollHandle) {
        let can_go = scroll.max_offset().y > px(0.);
        self.is_free = can_go && (by > px(0.) || !is_near(scroll));
    }
}

/// Whether the end is in sight, or all but.
pub(super) fn is_near(scroll: &ScrollHandle) -> bool {
    scroll.offset().y - NEAR <= -scroll.max_offset().y
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, Render, TestAppContext, Window, div, prelude::*};

    use super::*;

    struct Page {
        scroll: ScrollHandle,
        high: f32,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let body = div().h(px(self.high)).flex_none();
            div()
                .id("page")
                .h(px(100.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(body)
        }
    }

    #[gpui::test]
    fn it_follows_until_someone_scrolls_up(cx: &mut TestAppContext) {
        let scroll = ScrollHandle::new();
        let own = scroll.clone();
        let (page, cx) = cx.add_window_view(|_, _| Page {
            scroll: own,
            high: 300.,
        });
        let mut following = Following::default();
        let mut grow = |following: &mut Following| {
            following.grown(&scroll);
            page.update(cx, |page, cx| {
                page.high += 50.;
                cx.notify();
            });
            cx.run_until_parked();
            scroll.offset().y
        };
        let wheel = |following: &mut Following, by: f32| {
            scroll.set_offset(scroll.offset() + point(px(0.), px(by)));
            following.wheeled(px(by), &scroll);
        };
        following.begin(&scroll);
        assert_eq!(grow(&mut following), px(-250.));
        assert_eq!(grow(&mut following), px(-300.));
        // A little is enough to let go, though the end is still near.
        wheel(&mut following, 10.);
        assert_eq!(grow(&mut following), px(-290.));
        wheel(&mut following, -30.);
        assert_eq!(grow(&mut following), px(-400.), "near the end again");
        wheel(&mut following, 200.);
        assert_eq!(grow(&mut following), px(-200.));
        assert!(!is_near(&scroll));
        following.begin(&scroll);
        assert!(is_near(&scroll));
    }
}
