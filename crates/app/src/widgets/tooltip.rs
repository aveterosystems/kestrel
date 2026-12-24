//! The name and shortcut of a button, shown when the pointer rests on it.

use gpui::{
    AnyView, App, AppContext, Context, Global, IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled,
    Window, div, prelude::*, px,
};

use crate::theme::Theme;

/// The small label that explains what the pointer is over.
struct Tip {
    theme: Theme,
    text: SharedString,
    keys: String,
}

/// Where the mouse was last pressed.
#[derive(Default)]
pub(crate) struct Pressed(pub Point<Pixels>);

impl Global for Pressed {}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        // A button that was just pressed needs no more explaining, and may have opened a menu here.
        if cx.default_global::<Pressed>().0 == window.mouse_position() {
            return div();
        }
        div().pt(px(6.)).pl(px(2.)).child(
            div()
                .flex()
                .gap(px(10.))
                .px(px(11.))
                .py(px(6.))
                .max_w(px(320.))
                .bg(theme.float)
                .rounded(px(10.))
                .shadow(theme.lift())
                .text_color(theme.ink)
                .text_size(px(12.5))
                .line_height(px(17.5))
                .child(self.text.clone())
                .when(!self.keys.is_empty(), |s| {
                    s.child(div().text_color(theme.ink3).child(self.keys.clone()))
                }),
        )
    }
}

pub(crate) fn tip(
    t: &Theme,
    text: impl Into<SharedString>,
    keys: String,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (theme, text) = (t.clone(), text.into());
    move |_, cx| {
        let (theme, text, keys) = (theme.clone(), text.clone(), keys.clone());
        cx.new(|_| Tip { theme, text, keys }).into()
    }
}
