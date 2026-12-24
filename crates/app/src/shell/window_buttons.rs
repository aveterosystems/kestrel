//! The buttons that shrink, grow and close the window. A Mac draws its own.

use gpui::{Context, IntoElement, div};

use crate::workspace::Workspace;

/// Minimise, maximise and close, where the system leaves them to us.
#[cfg(not(target_os = "macos"))]
pub(super) fn window_buttons(workspace: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    use crate::{
        editing::Then,
        widgets::{icon_button, icons},
    };
    use gpui::{MouseButton, WindowControlArea, prelude::*};

    let theme = &workspace.theme;
    let one = |id: &'static str, name: &'static str, body: &'static str, area| {
        icon_button(id, name, body, false, theme)
            .window_control_area(area)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    div()
        .flex()
        .child(
            one("minimise", "Minimise", icons::MINIMISE, WindowControlArea::Min)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            one("maximise", "Maximise", icons::MAXIMISE, WindowControlArea::Max)
                .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            one("close", "Close", icons::CLOSE, WindowControlArea::Close)
                .on_click(cx.listener(|this, _, window, cx| this.leave(Then::Close, window, cx))),
        )
}

#[cfg(target_os = "macos")]
pub(super) fn window_buttons(_: &Workspace, _: &mut Context<Workspace>) -> impl IntoElement + use<> {
    div()
}
