//! The ring that turns while something is worked out.

use std::{sync::OnceLock, time::Instant};

use gpui::{App, Div, Styled, Window, div, prelude::*, px};

use crate::{
    theme::Theme,
    widgets::icons::{RING, turned},
};

/// How long it takes to go round once, in seconds.
const ROUND: f32 = 0.9;

/// The ring, in the colour of what is active. It stands still for whoever wants less motion.
pub(crate) fn turning(theme: &Theme, window: &Window, cx: &App) -> Div {
    static SINCE: OnceLock<Instant> = OnceLock::new();
    let mut by = 0.;
    if !cx.reduce_motion() {
        window.request_animation_frame();
        by = SINCE.get_or_init(Instant::now).elapsed().as_secs_f32() / ROUND % 1. * 360.;
    }
    div()
        .flex_none()
        .text_color(theme.gold)
        .child(turned(RING, by).size(px(14.)))
}
