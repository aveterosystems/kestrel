//! The frame every window inside this one stands in: its name, the button that closes it, and room at the edges.

use gpui::{Context, Div, FontWeight, Role, SharedString, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    layout::arrange::TITLE,
    widgets::{WINDOW, floating, icon_button, icons},
    workspace::Workspace,
};

/// The room between the edge of a window and what is in it. The words of its name line up with it.
pub(crate) const INSET: f32 = 24.;

/// What is left free around a window.
pub(super) const AROUND: f32 = 16.;

/// How wide and high a window can be. It stays below the title bar, where the system's own buttons are.
pub(crate) fn room_for_window(window: &Window) -> (f32, f32) {
    let screen = window.viewport_size();
    (
        f32::from(screen.width) - 2. * AROUND,
        f32::from(screen.height) - TITLE - AROUND,
    )
}

impl Workspace {
    pub(crate) fn window_frame(
        &self,
        id: &'static str,
        name: impl Into<SharedString>,
        wide: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = name.into();
        let title = div()
            .text_size(px(18.))
            .line_height(px(25.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.clone());
        let close = icon_button("close", "Close", icons::CLOSE, false, &self.theme)
            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)));
        floating(&self.theme, WINDOW)
            .id(id)
            .role(Role::Dialog)
            .aria_label(name)
            .debug_selector(|| id.into())
            .w(px(wide))
            .flex()
            .flex_col()
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pl(px(INSET))
                    .pr(px(14.))
                    .pt(px(14.))
                    .pb(px(4.))
                    .child(title)
                    .child(close),
            )
    }
}
