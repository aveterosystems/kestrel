//! Changing one colour by its lightness, strength and hue.

use gpui::{Context, Div, IntoElement, SharedString, Styled, div, prelude::*, px};

use crate::{
    overlays::popovers::slide_row,
    theme::{hex, oklch, to_hex, to_oklch},
    widgets::{press, slider},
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
                press(("colour", id), format!("{name} colour"), theme)
                    .aria_expanded(open)
                    .w(px(26.))
                    .h(px(22.))
                    .rounded(px(6.))
                    .bg(hex(colour))
                    .border_1()
                    .border_color(if open { theme.ink } else { theme.line })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = &mut this.overlay {
                            o.paint = if o.paint == Some(what) { None } else { Some(what) };
                        }
                        cx.notify();
                    })),
            )
    }

    pub(super) fn colour_editor(&self, what: ColourOf, colour: u32, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (l, c, h) = to_oklch(colour);
        let set = move |this: &mut Self, cx: &mut Context<Self>, colour: u32| {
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
        let mix = |l, c, h| to_hex(oklch(l, c, h));
        div()
            .mb(px(6.))
            .px(px(10.))
            .py(px(5.))
            .mx(px(-6.))
            .rounded(px(8.))
            .bg(theme.field)
            .child(slide_row(
                "Light",
                slider("light", "Lightness", l, true, theme, cx, move |this, v, _, cx| {
                    set(this, cx, mix(v.clamp(0.05, 0.98), c, h));
                }),
            ))
            .child(slide_row(
                "Colour",
                slider(
                    "vivid",
                    "Strength of colour",
                    (c / 0.3).min(1.),
                    true,
                    theme,
                    cx,
                    move |this, v, _, cx| {
                        // Never quite grey, or the hue would be lost with it.
                        set(this, cx, mix(l, (v * 0.3).max(0.004), h));
                    },
                ),
            ))
            .child(slide_row(
                "Hue",
                slider("hue", "Hue", h / 360., false, theme, cx, move |this, v, _, cx| {
                    set(this, cx, mix(l, c, (v * 360.).min(359.9)));
                }),
            ))
            .child(
                div()
                    .text_color(theme.ink3)
                    .text_size(px(12.))
                    .child(format!("#{colour:06x}")),
            )
    }
}
