//! The areas of a colour picker to point in: the shades of a hue, and the hues.

use gpui::{
    Bounds, Div, Entity, HitboxBehavior, KeyDownEvent, Pixels, Point, Role, Stateful, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, size,
};

use super::picker::Picking;
use crate::{
    theme::{Hsv, Theme, hex},
    widgets::{highlight::ring, scrolling::asks_for_sight, while_held},
};

const ROUND: Pixels = px(6.);

/// What there is to point at. Places in it go from 0 to 1, across and down.
#[derive(Clone, Copy)]
pub(super) enum Pad {
    /// Stronger to the right and darker downwards.
    Shades,
    Hues,
}

impl Pad {
    fn name(self) -> &'static str {
        match self {
            Pad::Shades => "Strength and brightness",
            Pad::Hues => "Hue",
        }
    }

    fn place(self, at: Hsv) -> Point<f32> {
        match self {
            Pad::Shades => point(at.strength, 1. - at.brightness),
            Pad::Hues => point(at.hue, 0.5),
        }
    }

    fn go(self, at: Hsv, to: Point<f32>) -> Hsv {
        let to = to.map(|v| v.clamp(0., 1.));
        match self {
            Pad::Shades => Hsv {
                strength: to.x,
                brightness: 1. - to.y,
                ..at
            },
            Pad::Hues => Hsv { hue: to.x, ..at },
        }
    }

    fn paint(self, b: Bounds<Pixels>, at: Hsv, window: &mut Window) {
        match self {
            Pad::Shades => paint_shades(b, at.hue, window),
            Pad::Hues => paint_hues(b, window),
        }
    }
}

/// An area that takes the picker to where it is pressed or dragged, and by the arrow keys.
pub(super) fn pad(pad: Pad, at: Hsv, picking: &Entity<Picking>, theme: &Theme) -> Stateful<Div> {
    let (by_key, by_hand) = (picking.clone(), picking.clone());
    let shadow = ring(theme);
    let place = pad.place(at);
    div()
        .id(pad.name())
        .debug_selector(|| pad.name().into())
        .role(Role::Slider)
        .aria_label(pad.name())
        .aria_numeric_value(f64::from(place.x))
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(1.)
        .tab_index(0)
        .rounded(ROUND)
        .cursor_crosshair()
        .focus_visible(move |s| s.shadow(shadow))
        .child(asks_for_sight())
        .on_key_down(move |e: &KeyDownEvent, window, cx| {
            let by = match e.keystroke.key.as_str() {
                "left" => point(-0.02, 0.),
                "right" => point(0.02, 0.),
                "up" => point(0., -0.02),
                "down" => point(0., 0.02),
                _ => return,
            };
            cx.stop_propagation();
            by_key.update(cx, |picking, cx| picking.go(pad.go(at, place + by), window, cx));
        })
        .child(
            canvas(
                |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                move |b, hit, window, cx| {
                    pad.paint(b, at, window);
                    let shown = match pad {
                        Pad::Shades => at,
                        Pad::Hues => Hsv {
                            strength: 1.,
                            brightness: 1.,
                            ..at
                        },
                    };
                    let spot = point(b.size.width * place.x, b.size.height * place.y);
                    paint_knob(b.origin + spot, shown.colour(), window);
                    while_held(hit, window, cx, move |to, window, cx| {
                        let to = to - b.origin;
                        let to = point(to.x / b.size.width, to.y / b.size.height);
                        by_hand.update(cx, |picking, cx| picking.go(pad.go(picking.at(), to), window, cx));
                    });
                },
            )
            .size_full(),
        )
}

/// White to the hue across, with black over it from the top down.
fn paint_shades(b: Bounds<Pixels>, hue: f32, window: &mut Window) {
    let pure = Hsv {
        hue,
        strength: 1.,
        brightness: 1.,
    };
    let across = linear_gradient(
        90.,
        linear_color_stop(gpui::white(), 0.),
        linear_color_stop(hex(pure.colour()), 1.),
    );
    let down = linear_gradient(
        180.,
        linear_color_stop(gpui::transparent_black(), 0.),
        linear_color_stop(gpui::black(), 1.),
    );
    window.paint_quad(fill(b, across).corner_radii(ROUND));
    window.paint_quad(fill(b, down).corner_radii(ROUND));
}

/// Once round the hues. A gradient goes between two colours, so there is one for each sixth.
fn paint_hues(b: Bounds<Pixels>, window: &mut Window) {
    const ROUND_THE_HUES: [u32; 7] = [0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
    let wide = b.size.width / 6.;
    for (i, ends) in ROUND_THE_HUES.windows(2).enumerate() {
        let part = Bounds::new(point(b.left() + wide * i as f32, b.top()), size(wide, b.size.height));
        let colours = linear_gradient(
            90.,
            linear_color_stop(hex(ends[0]), 0.),
            linear_color_stop(hex(ends[1]), 1.),
        );
        let mut quad = fill(part, colours);
        if i == 0 {
            (quad.corner_radii.top_left, quad.corner_radii.bottom_left) = (ROUND, ROUND);
        } else if i == 5 {
            (quad.corner_radii.top_right, quad.corner_radii.bottom_right) = (ROUND, ROUND);
        }
        window.paint_quad(quad);
    }
}

/// A white ring with a dark edge, which shows on any colour.
fn paint_knob(at: Point<Pixels>, colour: u32, window: &mut Window) {
    for (wide, shade) in [
        (18., gpui::black().opacity(0.35)),
        (16., gpui::white()),
        (11., hex(colour)),
    ] {
        let disc = Bounds::centered_at(at, size(px(wide), px(wide)));
        window.paint_quad(fill(disc, shade).corner_radii(px(wide / 2.)));
    }
}
