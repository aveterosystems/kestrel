//! What lights up under the pointer or shows where the keyboard is.

use gpui::{BoxShadow, HitboxBehavior, Hsla, IntoElement, Styled, canvas, fill, px};
use gpui_base::motion::Easing;

use crate::{theme::Theme, widgets::motion::eased};

/// Shows where the keyboard is. It is drawn inside, as a shadow outside would also fill whatever has
/// no colour of its own.
pub(crate) fn ring(theme: &Theme) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), theme.act).spread_radius(px(2.)).inset()]
}

/// The colour that fades in behind something under the pointer.
pub(crate) fn wash(colour: Hsla, radius: f32) -> impl IntoElement {
    canvas(
        |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
        move |b, hit, window, cx| {
            let on = f32::from(u8::from(hit.is_hovered(window)));
            let a = eased("wash", on, 140, Easing::EaseOut, window, cx);
            if a > 0. {
                window.paint_quad(fill(b, colour.opacity(a)).corner_radii(px(radius)));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The colour behind something that is on, which fades when that changes.
pub(crate) fn lit(colour: Hsla, on: bool, radius: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, (), window, cx| {
            let a = eased("lit", f32::from(u8::from(on)), 180, Easing::EaseOut, window, cx);
            if a > 0. {
                window.paint_quad(fill(b, colour.opacity(a)).corner_radii(px(radius)));
            }
        },
    )
    .absolute()
    .inset_0()
}
