//! Names with KiCad's marks, drawn as the drawings do: a bar over letters, and raised and lowered ones.

use ecad_text::{Script, pieces};
use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::*, px,
};

/// A name as it is drawn. One without marks is a plain text, which can end in dots where it does not fit.
pub(crate) fn marked(name: impl Into<SharedString>) -> AnyElement {
    let name = name.into();
    if name.contains('{') {
        Marked(name).into_any_element()
    } else {
        name.into_any_element()
    }
}

#[derive(IntoElement)]
struct Marked(SharedString);

impl RenderOnce for Marked {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let high = style.line_height_in_pixels(window.rem_size());
        div()
            .flex()
            .whitespace_nowrap()
            .children(pieces(&self.0).into_iter().map(|piece| {
                let (scale, down) = match piece.script {
                    Script::Line => (1., 0.),
                    Script::Raised => (0.8, -0.2),
                    Script::Lowered => (0.8, 0.2),
                };
                let bar = div().absolute().left_0().right_0().top((high - size) / 2. - px(1.));
                div()
                    .relative()
                    .flex_none()
                    .top(size * down)
                    .line_height(high)
                    .text_size(size * scale)
                    .child(piece.text.to_owned())
                    .when(piece.barred, |s| s.child(bar.h(px(1.)).bg(style.color)))
            }))
    }
}
