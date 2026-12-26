//! Changing one colour by its lightness, strength and hue.

use gpui::{Context, Div, IntoElement, SharedString, Styled, div, prelude::*, px};

use crate::{
    widgets::{colour_button, colour_sliders},
    workspace::Workspace,
};

/// A colour open for editing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ColourOf {
    Accent,
    Layer(usize),
}

impl Workspace {
    pub(super) fn colour_row(
        &self,
        name: SharedString,
        what: ColourOf,
        colour: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let open = self.overlay.as_ref().is_some_and(|o| o.paint == Some(what));
        let id = match what {
            ColourOf::Accent => 1000,
            ColourOf::Layer(i) => i,
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(28.))
            .child(div().flex_1().child(name.clone()))
            .child(
                colour_button(("colour", id), format!("{name} colour"), Some(colour), open, theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(o) = &mut this.overlay {
                            o.paint = if o.paint == Some(what) { None } else { Some(what) };
                        }
                        cx.notify();
                    }),
                ),
            )
    }

    pub(super) fn colour_editor(&self, what: ColourOf, colour: u32, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let set = move |this: &mut Self, colour: u32, cx: &mut Context<Self>| {
            this.restyle(cx, |looks| match what {
                ColourOf::Accent => {
                    let mut s = looks.scheme();
                    s.accent = colour;
                    looks.own = Some(s);
                }
                ColourOf::Layer(i) => {
                    looks.my_layers().insert(i, colour);
                }
            });
        };
        div()
            .mb(px(6.))
            .px(px(10.))
            .py(px(5.))
            .mx(px(-6.))
            .rounded(px(8.))
            .bg(theme.field)
            .child(colour_sliders("mix", colour, theme, cx, set))
            .child(
                div()
                    .text_color(theme.ink3)
                    .text_size(px(12.))
                    .child(format!("#{colour:06x}")),
            )
    }
}
