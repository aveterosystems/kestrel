//! A switch, with a name beside it or alone, and a box to tick.

use gpui::{
    Bounds, Div, ElementId, Half, IntoElement, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Toggled, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
        icons::{self, icon},
        motion::{POP, eased},
    },
};

/// A switch with its name to the left.
pub(crate) fn tick(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool, theme: &Theme) -> Stateful<Div> {
    mixed_tick(id, name, Some(on), theme)
}

/// The same for several things at once. `None` stands half way, as it is on for only some of them.
pub(crate) fn mixed_tick(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: Option<bool>,
    theme: &Theme,
) -> Stateful<Div> {
    let name = name.into();
    press(id, name.clone(), theme)
        .role(Role::Switch)
        .aria_toggled(toggled(on))
        .flex_1()
        .min_w_0()
        .min_h(px(26.))
        // The ring that shows the keyboard is here then clears the text.
        .mx(px(-6.))
        .px(px(6.))
        .gap(px(9.))
        .justify_between()
        .rounded(px(6.))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(knob(on, theme))
}

/// A switch alone, for a line that says itself what it is for. `name` is only read out.
pub(crate) fn switch(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: bool,
    theme: &Theme,
) -> Stateful<Div> {
    mixed_switch(id, name, Some(on), theme)
}

/// The same for several things at once, as [`mixed_tick`].
pub(crate) fn mixed_switch(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: Option<bool>,
    theme: &Theme,
) -> Stateful<Div> {
    press(id, name, theme)
        .role(Role::Switch)
        .aria_toggled(toggled(on))
        .flex_none()
        .rounded(px(8.))
        .child(knob(on, theme))
}

fn toggled(on: Option<bool>) -> Toggled {
    match on {
        Some(true) => Toggled::True,
        Some(false) => Toggled::False,
        None => Toggled::Mixed,
    }
}

fn knob(on: Option<bool>, theme: &Theme) -> impl IntoElement + use<> {
    let ink = if on == Some(true) { theme.act_ink } else { theme.ink };
    let (track, act) = (theme.line, theme.act);
    let place = on.map_or(0.5, |on| f32::from(u8::from(on)));
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            let k = eased("knob", place, 260, POP, window, cx);
            let fade = k.clamp(0., 1.);
            window.paint_quad(fill(b, track.blend(act.opacity(fade))).corner_radii(px(8.)));
            let knob = Bounds::new(b.origin + point(px(2. + 10. * k), px(2.)), size(px(12.), px(12.)));
            window.paint_quad(fill(knob, ink).corner_radii(knob.size.width.half()));
        },
    )
    .flex_none()
    .w(px(26.))
    .h(px(16.))
}

/// A box to tick in a list. Without an answer some of what it stands for is ticked.
pub(crate) fn tick_box(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    on: Option<bool>,
    theme: &Theme,
) -> Stateful<Div> {
    let toggled = on.map_or(Toggled::Mixed, Toggled::from);
    let dash = || div().w(px(7.)).h(px(2.)).rounded(px(1.)).bg(theme.act);
    press(id, name, theme)
        .role(Role::CheckBox)
        .aria_toggled(toggled)
        .size(px(16.))
        .justify_center()
        .rounded(px(5.))
        .when(on == Some(true), |s| {
            s.bg(theme.act)
                .text_color(theme.act_ink)
                .child(icon(icons::TICK).size(px(14.)))
        })
        .when(on != Some(true), |s| {
            s.bg(theme.field).border_1().border_color(theme.ink3)
        })
        .when(on.is_none(), |s| s.child(dash()))
}
