//! A switch, with a name beside it or alone.

use gpui::{
    Bounds, Div, ElementId, Half, IntoElement, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Toggled, canvas, div, fill, point, px, size,
};

use crate::{
    theme::Theme,
    widgets::{
        buttons::press,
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
    press(id, name, theme)
        .role(Role::Switch)
        .aria_toggled(toggled(Some(on)))
        .flex_none()
        .rounded(px(8.))
        .child(knob(Some(on), theme))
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
