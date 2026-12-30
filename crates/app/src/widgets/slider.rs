//! A slider, and following the pointer while something is held.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, Div, ElementId, Hitbox, HitboxBehavior, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Role, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, px, size,
};

use crate::{
    theme::Theme,
    widgets::{
        highlight::ring,
        motion::{POP, eased},
        scrolling::asks_for_sight,
    },
};

/// A slider from 0 to 1. It moves by drag, by click, and by the arrow keys. `fills` is for a value
/// that is an amount, and not for one such as a hue.
pub(crate) fn slider<V: 'static>(
    id: impl Into<ElementId>,
    name: &'static str,
    value: f32,
    fills: bool,
    theme: &Theme,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, f32, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (on, off, knob) = (theme.ink2, theme.line, theme.ink);
    let view = cx.entity();
    let by_key = set.clone();
    let shadow = ring(theme);
    div()
        .id(id)
        .role(Role::Slider)
        .aria_label(name)
        .aria_numeric_value(f64::from(value))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
        .tab_index(0)
        .flex_1()
        .min_w_0()
        .h(px(18.))
        .rounded(px(6.))
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(shadow).text_bg(gpui::transparent_black()))
        .child(asks_for_sight().into_any_element())
        .on_key_down(cx.listener(move |this, e: &gpui::KeyDownEvent, window, cx| {
            let d = match e.keystroke.key.as_str() {
                "left" | "down" => -0.02,
                "right" | "up" => 0.02,
                _ => return,
            };
            cx.stop_propagation();
            by_key(this, (value + d).clamp(0., 1.), window, cx);
        }))
        .child(
            canvas(
                |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                move |b, hit, window, cx| {
                    let room = b.size.width - px(14.);
                    let line = |w: Pixels| Bounds::new(point(b.left(), b.center().y - px(2.)), size(w, px(4.)));
                    window.paint_quad(fill(line(b.size.width), off).corner_radii(px(4.)));
                    if fills {
                        window.paint_quad(fill(line(room * value + px(7.)), on).corner_radii(px(4.)));
                    }
                    let put = move |at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                        let v = caught((at.x - b.left() - px(7.)) / room);
                        view.update(cx, |this, cx| set(this, v, window, cx));
                    };
                    let hovered = hit.is_hovered(window);
                    let held = while_held(hit, window, cx, put);
                    let grown = eased("knob", if hovered || held { 8. } else { 7. }, 200, POP, window, cx);
                    let c = point(b.left() + px(7.) + room * value, b.center().y);
                    let at = Bounds::centered_at(c, size(px(grown * 2.), px(grown * 2.)));
                    window.paint_quad(fill(at, knob).corner_radii(px(grown)));
                },
            )
            .size_full(),
        )
}

/// Tells `put` where the pointer is, from a press on `hit` until it is let go, wherever it goes. To be called while
/// drawing. Whether it is held now.
pub(crate) fn while_held(
    hit: Hitbox,
    window: &mut Window,
    cx: &mut App,
    put: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static + Clone,
) -> bool {
    // Kept between frames, as every change of value draws it anew.
    let kept = window.use_keyed_state("held", cx, |_, _| Rc::new(Cell::new(false)));
    let held = kept.read(cx).clone();
    let (down, up, drag, now) = (held.clone(), held.clone(), put.clone(), held.get());
    window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
        if phase.bubble() && hit.is_hovered(window) {
            down.set(true);
            put(e.position, window, cx);
        }
    });
    window.on_mouse_event(move |e: &gpui::MouseMoveEvent, _, window, cx| {
        if held.get() {
            drag(e.position, window, cx);
        }
    });
    window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, _| up.set(false));
    now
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

/// What a pointer at a share of the way along sets. Close to an end it is the end, as one put back to nothing by hand
/// would otherwise keep a trace that nobody sees.
fn caught(share: f32) -> f32 {
    match share {
        ..0.01 => 0.,
        0.99.. => 1.,
        share => share,
    }
}

#[cfg(test)]
mod tests {
    use super::caught;

    #[test]
    fn a_slider_put_back_nearly_to_its_end_is_at_its_end() {
        let shares = [-0.4, 0.0005, 0.02, 0.5, 0.98, 0.995, 1.3];
        assert_eq!(shares.map(caught), [0., 0., 0.02, 0.5, 0.98, 1., 1.]);
    }
}
