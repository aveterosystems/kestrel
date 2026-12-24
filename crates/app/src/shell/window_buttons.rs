//! The buttons that shrink, grow and close the window. A Mac draws its own.

use gpui::{IntoElement, div};

use crate::theme::Theme;

/// Minimise, maximise and close, where the system leaves them to us.
#[cfg(not(target_os = "macos"))]
pub(super) fn window_buttons(theme: &Theme) -> impl IntoElement + use<> {
    use crate::widgets::{icon_button, icons};
    use gpui::{MouseButton, WindowControlArea, prelude::*};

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
                .on_click(|_, window, _| window.remove_window()),
        )
}

#[cfg(target_os = "macos")]
pub(super) fn window_buttons(_: &Theme) -> impl IntoElement + use<> {
    div()
}
