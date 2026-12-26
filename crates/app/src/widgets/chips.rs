//! A small button that stays pressed: something that is in or out, or true or not.

use gpui::{
    ElementId, InteractiveElement, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, div, pattern_slash, prelude::*, px,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
        highlight::wash,
        icons::{self, icon},
    },
};

/// A chip with its name, and a tick while it is on. `None` is on for only some of several things, which its name
/// should say.
pub(crate) fn chip(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: Option<bool>,
    theme: &Theme,
) -> Stateful<gpui::Div> {
    let name = name.into();
    let over = theme.ink;
    press(id, name.clone(), theme)
        .role(Role::CheckBox)
        .aria_toggled(on.map_or(Toggled::Mixed, Toggled::from))
        .flex_auto()
        .max_w(px(110.))
        .h(px(29.))
        .px(px(4.))
        .gap(px(3.))
        .justify_center()
        .rounded(px(7.))
        .shadow(theme.edge())
        .text_color(if on == Some(true) { theme.ink } else { theme.ink3 })
        .hover(move |s| s.text_color(over))
        .when(on == Some(true), |s| s.bg(theme.raised))
        .when(on.is_none(), |s| {
            s.bg(pattern_slash(theme.raised, 4., 4.)).text_color(theme.ink2)
        })
        .when(on == Some(false), |s| s.child(wash(theme.raised, 7.)))
        .when(on == Some(true), |s| {
            s.child(div().text_color(theme.ok).child(icon(icons::TICK).size(px(14.))))
        })
        .child(div().relative().whitespace_nowrap().child(name))
}
