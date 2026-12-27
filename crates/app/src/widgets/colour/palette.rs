//! Colours to begin with, in a grid under the picker.

use gpui::{Context, Div, SharedString, Styled, div, prelude::*, px};

use crate::{
    theme::{Theme, hex, oklch, to_hex, to_oklch},
    widgets::press,
};

/// They stand out from each other on a dark ground and on a light one.
pub(super) const COLOURS: [(u32, &str); 10] = [
    (0xe5484d, "Red"),
    (0xf07a26, "Orange"),
    (0xd9a514, "Yellow"),
    (0x4aa84e, "Green"),
    (0x17a398, "Teal"),
    (0x2b9fe0, "Light blue"),
    (0x4a6cf0, "Blue"),
    (0x9a5be0, "Violet"),
    (0xdb4f9f, "Pink"),
    (0x8b9098, "Grey"),
];

/// The shades of each, from the top row down.
#[derive(Clone, Copy, Debug)]
pub(super) enum Shade {
    Pale,
    Light,
    Plain,
    Dark,
}

impl Shade {
    pub(super) const ALL: [Self; 4] = [Self::Pale, Self::Light, Self::Plain, Self::Dark];

    pub(super) fn of(self, colour: u32) -> u32 {
        let (light, strong, hue) = to_oklch(colour);
        let (light, strong) = match self {
            Self::Pale => (light + (1. - light) * 0.62, strong * 0.45),
            Self::Light => (light + (1. - light) * 0.32, strong * 0.8),
            Self::Plain => return colour,
            Self::Dark => (light * 0.68, strong * 0.8),
        };
        to_hex(oklch(light, strong, hue))
    }

    fn name(self, colour: &str) -> SharedString {
        match self {
            Self::Plain => colour.to_owned().into(),
            shade => format!("{colour}, {}", format!("{shade:?}").to_lowercase()).into(),
        }
    }
}

/// The colours, with the one that is on marked.
pub(crate) fn palette<V: 'static>(
    on: Option<u32>,
    theme: &Theme,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, u32, &mut Context<V>) + 'static + Clone,
) -> Div {
    let rows = Shade::ALL.map(|shade| {
        let swatches = COLOURS.map(|(colour, name)| {
            let (colour, name, set) = (shade.of(colour), shade.name(name), set.clone());
            let is_on = on == Some(colour);
            press(name.clone(), name.clone(), theme)
                .debug_selector(move || name.into())
                .aria_toggled(if is_on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .size(px(18.))
                .rounded(px(5.))
                .bg(hex(colour))
                .when(is_on, |s| {
                    let mark = div().absolute().inset(px(-3.)).rounded(px(8.)).border_2();
                    s.child(mark.border_color(theme.ink))
                })
                .on_click(cx.listener(move |this, _, _, cx| set(this, colour, cx)))
        });
        div().flex().justify_between().children(swatches)
    });
    div().flex().flex_col().gap(px(5.)).pt(px(7.)).children(rows)
}
