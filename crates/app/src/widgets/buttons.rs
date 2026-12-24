//! Things to press.

use gpui::{
    Div, ElementId, Hsla, InteractiveElement, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, div, prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{
        highlight::{ring, wash},
        icons::icon,
        scrolling::asks_for_sight,
    },
};

/// A thing to press, with a name for screen readers. The caller adds the contents and `on_click`.
pub fn press(id: impl Into<ElementId>, name: impl Into<SharedString>, t: &Theme) -> Stateful<Div> {
    let shadow = ring(t);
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
        .focus_visible(move |s| s.shadow(shadow).text_bg(gpui::transparent_black()))
        .child(asks_for_sight())
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    body: &'static str,
    small: bool,
    t: &Theme,
) -> Stateful<Div> {
    let (side, radius, ink, over) = if small {
        (24., 7., t.ink3, t.ink)
    } else {
        (30., 9., t.ink2, t.ink)
    };
    press(id, name, t)
        .size(px(side))
        .justify_center()
        .rounded(px(radius))
        .text_color(ink)
        .hover(move |s| s.text_color(over))
        .child(wash(t.raised, radius))
        .child(icon(body))
}

/// A bordered button with a word in it.
pub fn button(id: impl Into<ElementId>, name: impl Into<SharedString>, t: &Theme) -> Stateful<Div> {
    let (name, over) = (name.into(), t.pick_ink);
    press(id, name.clone(), t)
        .h(px(27.))
        .px(px(10.))
        .justify_center()
        .rounded(px(7.))
        .bg(t.field)
        .shadow(t.edge())
        .hover(move |s| s.text_color(over))
        .child(wash(t.pick, 7.))
        .child(div().relative().child(name))
}

/// A word that turns into a button under the pointer.
pub fn quiet(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool, t: &Theme) -> Stateful<Div> {
    let (name, over) = (name.into(), t.ink);
    press(id, name.clone(), t)
        .h(px(25.))
        .px(px(9.))
        .rounded(px(8.))
        .text_color(if on { t.ink } else { t.ink3 })
        .when(on, |s| s.bg(t.raised))
        .hover(move |s| s.text_color(over))
        .child(wash(t.raised, 8.))
        .child(div().relative().child(name))
}

pub fn link(id: impl Into<ElementId>, name: impl Into<SharedString>, t: &Theme) -> Stateful<Div> {
    let name = name.into();
    press(id, name.clone(), t)
        .text_color(t.link)
        .rounded(px(4.))
        .hover(|s| s.underline())
        .child(name)
}

/// A square of a layer's colour.
pub fn swatch(colour: Hsla) -> Div {
    div().flex_none().size(px(9.)).rounded(px(3.)).bg(colour)
}
