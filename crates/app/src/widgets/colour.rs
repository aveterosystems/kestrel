//! A colour to choose: the button that shows it, and the sliders for its lightness, strength and hue.

use gpui::{Context, Div, ElementId, IntoElement, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use crate::{
    theme::{Theme, hex, oklch, to_hex, to_oklch},
    widgets::{press, slider},
};

/// A button in a colour, or empty while there is none. `open` while its sliders are on show.
pub(crate) fn colour_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    colour: Option<u32>,
    open: bool,
    theme: &Theme,
) -> Stateful<Div> {
    press(id, name, theme)
        .aria_expanded(open)
        .flex_none()
        .w(px(26.))
        .h(px(22.))
        .rounded(px(6.))
        .bg(colour.map_or(theme.field, hex))
        .border_1()
        .border_color(if open { theme.ink } else { theme.line })
}

/// The sliders that make a colour lighter, stronger or another.
pub(crate) fn colour_sliders<V: 'static>(
    id: impl Into<ElementId>,
    colour: u32,
    theme: &Theme,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, u32, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (l, c, h) = to_oklch(colour);
    let mix = |l, c, h| to_hex(oklch(l, c, h));
    let (lighten, strengthen, turn) = (set.clone(), set.clone(), set);
    let light = slider("light", "Lightness", l, true, theme, cx, move |this, v, _, cx| {
        lighten(this, mix(v.clamp(0.05, 0.98), c, h), cx);
    });
    let vivid = (c / 0.3).min(1.);
    let vivid = slider(
        "vivid",
        "Strength of colour",
        vivid,
        true,
        theme,
        cx,
        move |this, v, _, cx| {
            // Never quite grey, or the hue would be lost with it.
            strengthen(this, mix(l, (v * 0.3).max(0.004), h), cx);
        },
    );
    let hue = slider("hue", "Hue", h / 360., false, theme, cx, move |this, v, _, cx| {
        turn(this, mix(l, c, (v * 360.).min(359.9)), cx);
    });
    div()
        .id(id)
        .child(slide_row("Light", light))
        .child(slide_row("Colour", vivid))
        .child(slide_row("Hue", hue))
}

/// A name with its slider.
pub(crate) fn slide_row(name: &'static str, slider: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(px(26.))
        .child(div().w(px(74.)).flex_none().child(name))
        .child(slider)
}
