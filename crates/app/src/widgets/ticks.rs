//! A switch with a name beside it.

use gpui::{
    Bounds, Div, ElementId, Half, ParentElement, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, canvas, div, fill, point, px, size,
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
    let name = name.into();
    let (track, knob_on, knob_off) = (theme.line, theme.act_ink, theme.ink);
    let act = theme.act;
    press(id, name.clone(), theme)
        .role(Role::Switch)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .flex_1()
        .min_h(px(26.))
        // The ring that shows the keyboard is here then clears the text.
        .mx(px(-6.))
        .px(px(6.))
        .gap(px(9.))
        .justify_between()
        .rounded(px(6.))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            canvas(
                |_, _, _| {},
                move |b, _, window, cx| {
                    let k = eased("knob", f32::from(u8::from(on)), 260, POP, window, cx);
                    let fade = k.clamp(0., 1.);
                    window.paint_quad(fill(b, track.blend(act.opacity(fade))).corner_radii(px(8.)));
                    let knob = Bounds::new(b.origin + point(px(2. + 10. * k), px(2.)), size(px(12.), px(12.)));
                    window.paint_quad(
                        fill(knob, if on { knob_on } else { knob_off }).corner_radii(knob.size.width.half()),
                    );
                },
            )
            .flex_none()
            .w(px(26.))
            .h(px(16.)),
        )
}
