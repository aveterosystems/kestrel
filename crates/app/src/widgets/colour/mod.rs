//! A colour to choose: the button that shows it, and the picker that opens from it.
//!
//! - `picker`: the picker, with its box for a hex code; `palette`: colours to begin with
//! - `pad`: the two areas of it to point in: the shades of a hue, and the hues

mod pad;
mod palette;
mod picker;
#[cfg(test)]
mod tests;

use gpui::{Div, ElementId, SharedString, Stateful, Styled, div, prelude::*, px};

use crate::{
    theme::{Theme, hex},
    widgets::press,
};

pub(crate) use palette::palette;
pub(crate) use picker::colour_picker;

/// A button in a colour, or empty while there is none. `open` while its picker is on show.
pub(crate) fn colour_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    colour: Option<u32>,
    open: bool,
    theme: &Theme,
) -> Stateful<Div> {
    swatch(press(id, name, theme).aria_expanded(open), colour, open, theme)
}

/// The same with the name of what has the colour after it, for a grid of them.
pub(crate) fn named_colour(
    id: impl Into<ElementId>,
    name: SharedString,
    colour: u32,
    open: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let (ink, over) = (if open { theme.ink } else { theme.ink2 }, theme.ink);
    press(id, format!("{name} colour"), theme)
        .aria_expanded(open)
        .min_w_0()
        .h(px(28.))
        .gap(px(8.))
        .rounded(px(6.))
        .text_color(ink)
        .hover(move |s| s.text_color(over))
        .child(swatch(div(), Some(colour), open, theme))
        .child(div().min_w_0().truncate().child(name))
}

fn swatch<E: Styled>(body: E, colour: Option<u32>, open: bool, theme: &Theme) -> E {
    body.flex_none()
        .w(px(26.))
        .h(px(22.))
        .rounded(px(6.))
        .bg(colour.map_or(theme.field, hex))
        .border_1()
        .border_color(if open { theme.ink } else { theme.line })
}
