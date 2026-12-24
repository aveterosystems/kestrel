//! What floats over the window, and the small headings on it.

use gpui::{Div, FontWeight, Role, Stateful, div, prelude::*, px};

use crate::theme::Theme;

/// How round the corners are of the small windows, of menus and what opens under a button, and of messages and notes.
pub(crate) const WINDOW: f32 = 14.;
pub(crate) const MENU: f32 = 12.;
pub(crate) const NOTE: f32 = 10.;

/// Anything that floats: a window, a menu or a message.
pub(crate) fn floating(theme: &Theme, corner: f32) -> Div {
    div().rounded(px(corner)).bg(theme.float).shadow(theme.lift())
}

/// The heading of a part of it. What is added stands at its right.
pub(crate) fn heading(name: &'static str) -> Div {
    div()
        .flex()
        .justify_between()
        .items_center()
        .pt(px(12.))
        .pb(px(4.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(name)
}

/// The bar at the foot of a drawing, which lets a little of it through.
pub(crate) fn floating_bar(id: &'static str, about: &'static str, theme: &Theme) -> Stateful<Div> {
    floating(theme, NOTE)
        .bg(theme.float.opacity(0.92))
        .id(id)
        .role(Role::Toolbar)
        .aria_label(about)
        .occlude()
        .flex()
        .items_center()
        .h(px(36.))
        .max_w_full()
        .overflow_x_scroll()
}
