//! What the mouse wheel and the trackpad do.

use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    figures,
    settings::{Pointing, Scrolling},
    widgets::slider,
    workspace::Workspace,
};

const WHEEL: [(Scrolling, &str); 2] = [(Scrolling::Zooms, "Zoom"), (Scrolling::Moves, "Pan")];
const TRACKPAD: [(Scrolling, &str); 2] = [(Scrolling::Moves, "Pan"), (Scrolling::Zooms, "Zoom")];
const WAYS: [(bool, &str); 2] = [(false, "Zooms in"), (true, "Zooms out")];
const HELD: &str = if cfg!(target_os = "macos") {
    "With ⌘ held it always zooms."
} else {
    "With Ctrl held it always zooms. With Shift it pans sideways."
};

impl Workspace {
    pub(super) fn pointing_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let (now, usual) = (self.settings.pointing, Pointing::default());
        let wheel = self.seg_row(
            ("wheel", "Wheel"),
            &WHEEL,
            Of {
                now: now.wheel,
                usual: usual.wheel,
                set: |this, wheel, cx| this.set_pointing(cx, |pointing| pointing.wheel = wheel),
            },
            cx,
        );
        let way = self.seg_row(
            ("wheelUp", "Wheel up"),
            &WAYS,
            Of {
                now: now.reversed,
                usual: usual.reversed,
                set: |this, reversed, cx| this.set_pointing(cx, |pointing| pointing.reversed = reversed),
            },
            cx,
        );
        let trackpad = self.seg_row(
            ("trackpad", "Two fingers"),
            &TRACKPAD,
            Of {
                now: now.trackpad,
                usual: usual.trackpad,
                set: |this, trackpad, cx| this.set_pointing(cx, |pointing| pointing.trackpad = trackpad),
            },
            cx,
        );
        let speed = slider(
            "zoomSpeed",
            "Zoom speed",
            now.speed,
            false,
            &self.theme,
            cx,
            |this, speed, _, cx| {
                this.set_pointing(cx, |pointing| pointing.speed = speed);
            },
        );
        let speed = Row::new("Zoom speed", sliding(speed)).reset(
            now.speed != usual.speed,
            cx.listener(move |this, _, _, cx| this.set_pointing(cx, |pointing| pointing.speed = usual.speed)),
        );
        let inks = self.inks();
        vec![
            Group::new(
                "Mouse",
                vec![
                    wheel.about(HELD).found_by("scroll direction"),
                    way.found_by("reverse invert"),
                ],
            )
            .drawn(figures::mouse(&inks, &now)),
            Group::new("Trackpad", vec![trackpad.found_by("scroll")]).drawn(figures::trackpad(&inks, now.trackpad)),
            Group::new("Both", vec![speed.found_by("mouse wheel trackpad")])
                .drawn(figures::zoom_speed(&inks, now.speed)),
        ]
    }

    fn set_pointing(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Pointing)) {
        change(&mut self.settings.pointing);
        self.keep_setting(cx);
    }
}
