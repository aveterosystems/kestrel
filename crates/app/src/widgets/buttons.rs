//! Things to press.

use ecad_text::plain;
use gpui::{
    Div, ElementId, Hsla, InteractiveElement, MouseButton, ParentElement, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};

use crate::{
    keys::press::typing,
    theme::Theme,
    widgets::{
        highlight::{ring, wash},
        icons::icon,
        marked::marked,
        scrolling::asks_for_sight,
    },
};

/// A thing to press, with a name for screen readers. The caller adds the contents and `on_click`.
pub(crate) fn press(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let shadow = ring(theme);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .tab_index(0)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .whitespace_nowrap()
        .cursor_pointer()
        .active(|s| s.opacity(0.8))
        // The mouse leaves the keyboard where it is, so that keys still reach the drawing. Only a box lets go of it.
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            if !typing(&window.context_stack()) {
                window.prevent_default();
            }
        })
        .focus_visible(move |s| s.shadow(shadow).text_bg(gpui::transparent_black()))
        .child(asks_for_sight())
}

pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    body: &'static str,
    small: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let (side, radius, ink, over) = if small {
        (24., 7., theme.ink3, theme.ink)
    } else {
        (30., 9., theme.ink2, theme.ink)
    };
    press(id, name, theme)
        .size(px(side))
        .justify_center()
        .rounded(px(radius))
        .text_color(ink)
        .hover(move |s| s.text_color(over))
        .child(wash(theme.raised, radius))
        .child(icon(body))
}

/// A bordered button with a word in it.
pub(crate) fn button(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let (name, over) = (name.into(), theme.pick_ink);
    press(id, name.clone(), theme)
        .h(px(27.))
        .px(px(10.))
        .justify_center()
        .rounded(px(7.))
        .bg(theme.field)
        .shadow(theme.edge())
        .hover(move |s| s.text_color(over))
        .child(wash(theme.pick, 7.))
        .child(div().relative().child(name))
}

/// A small one without a ground of its own, for offers that should not stand out.
pub(crate) fn small_button(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    button(id, name, theme)
        .h(px(23.))
        .px(px(7.))
        .bg(gpui::transparent_black())
        .text_color(theme.ink2)
}

/// The button for what a window is there to do.
pub(crate) fn main_button(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let name = name.into();
    press(id, name.clone(), theme)
        .h(px(27.))
        .px(px(10.))
        .justify_center()
        .rounded(px(7.))
        .bg(theme.act)
        .text_color(theme.act_ink)
        .font_weight(gpui::FontWeight::MEDIUM)
        .hover(|s| s.opacity(0.92))
        .child(name)
}

/// A word that turns into a button under the pointer.
pub(crate) fn quiet(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool, theme: &Theme) -> Stateful<Div> {
    let (name, over) = (name.into(), theme.ink);
    press(id, name.clone(), theme)
        .h(px(25.))
        .px(px(9.))
        .rounded(px(8.))
        .text_color(if on { theme.ink } else { theme.ink3 })
        .when(on, |s| s.bg(theme.raised))
        .hover(move |s| s.text_color(over))
        .child(wash(theme.raised, 8.))
        .child(div().relative().min_w_0().truncate().child(name))
}

pub(crate) fn link(id: impl Into<ElementId>, name: impl Into<SharedString>, theme: &Theme) -> Stateful<Div> {
    let name = name.into();
    press(id, plain(&name), theme)
        .text_color(theme.link)
        .rounded(px(4.))
        .hover(|s| s.underline())
        .child(div().min_w_0().truncate().child(marked(name)))
}

/// A square of a layer's colour.
pub(crate) fn swatch(colour: Hsla) -> Div {
    div().flex_none().size(px(9.)).rounded(px(3.)).bg(colour)
}
