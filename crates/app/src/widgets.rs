//! The small pieces the window is built from: icons, buttons, switches, and the moving highlight.

use std::{cell::Cell, rc::Rc, time::Duration, time::Instant};

use gpui::{
    AnyView, App, AppContext, Bounds, BoxShadow, Canvas, Context, Div, ElementId, Entity, FontWeight, Global, Half,
    HitboxBehavior, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, Role, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Toggled, TransformationMatrix, Window, canvas, div,
    fill, point, prelude::*, px, radians, size,
};
use gpui_base::{
    input::{Input, InputState},
    motion::{Easing, Transition, transition},
};

use crate::{layout::Rect, theme::Theme};

/// How panels settle, how highlights glide, and how windows pop, as in the mockup.
pub const EASE: Easing = bezier(0.2, 0.8, 0.2, 1.);
pub const GLIDE: Easing = bezier(0.3, 1.2, 0.4, 1.);
pub const POP: Easing = bezier(0.3, 1.35, 0.5, 1.);
pub const SWAP: Easing = bezier(0.3, 0.7, 0.2, 1.);

const fn bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Easing {
    Easing::CubicBezier { x1, y1, x2, y2 }
}

pub fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A number that eases to each new target. Reduced motion makes it jump.
pub fn eased(id: impl Into<ElementId>, to: f32, time: u64, ease: Easing, window: &mut Window, cx: &mut App) -> f32 {
    transition(id.into(), to, Transition::new(ms(time)).easing(ease), window, cx)
}

/// How far through a timed change we are, from 0 to 1, asking for another frame until it ends.
pub fn progress(since: Instant, time: u64, window: &Window, cx: &App) -> f32 {
    let t = since.elapsed().as_secs_f32() * 1000. / time as f32;
    if t >= 1. || cx.reduce_motion() {
        return 1.;
    }
    window.request_animation_frame();
    t
}

pub mod icons {
    pub const DOTS: &str = r#"<path d="M4 8h.01M8 8h.01M12 8h.01" stroke-width="2"/>"#;
    pub const CLOSE: &str = r#"<path d="m4.5 4.5 7 7M11.5 4.5l-7 7"/>"#;
    pub const SEARCH: &str = r#"<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3.5 3.5"/>"#;
    pub const LEFT: &str = r#"<path d="M4 3h8a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 12 13H4a1.5 1.5 0 0 1-1.5-1.5v-7A1.5 1.5 0 0 1 4 3zM6.5 3v10"/>"#;
    pub const RIGHT: &str = r#"<path d="M4 3h8a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 12 13H4a1.5 1.5 0 0 1-1.5-1.5v-7A1.5 1.5 0 0 1 4 3zM9.5 3v10"/>"#;
    pub const FLIP: &str = r#"<path d="M8 2v12M6 5 2.5 8 6 11zM10 5l3.5 3L10 11z"/>"#;
    pub const FIT: &str = r#"<path d="M2.5 6V3.5a1 1 0 0 1 1-1H6M10 2.5h2.5a1 1 0 0 1 1 1V6M13.5 10v2.5a1 1 0 0 1-1 1H10M6 13.5H3.5a1 1 0 0 1-1-1V10"/>"#;
    pub const FILTER: &str = r#"<path d="M2.5 3h11L9.5 8v5l-3-1.5V8z"/>"#;
    pub const EYE: &str =
        r#"<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="1.9"/>"#;
    pub const EYE_OFF: &str =
        r#"<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><path d="M3 13 13 3"/>"#;
    /// Drawn pointing down, and turned for a closed section.
    pub const CARET: &str = r#"<path d="M5.2 6.6 8 9.4l2.8-2.8" stroke-width="1.5"/>"#;
    pub const TICK: &str = r#"<path d="M4 8.2l2.8 2.8L12 5.4" stroke-width="1.6"/>"#;
    #[cfg(not(target_os = "macos"))]
    pub const MINIMISE: &str = r#"<path d="M4 8h8"/>"#;
    #[cfg(not(target_os = "macos"))]
    pub const MAXIMISE: &str = r#"<path d="M4.5 4.5h7v7h-7z"/>"#;

    pub fn tool(id: &str) -> &'static str {
        match id {
            "select" => r#"<path d="M4 2.5v10l2.6-2.4 1.7 3.7 1.7-.8-1.7-3.6H12z"/>"#,
            "route" => {
                r#"<path d="M3.5 12.5H7l4-4v-5M2 12.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 0 0-3 0M9.5 3.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 0 0-3 0"/>"#
            }
            "pair" => r#"<path d="M2 10h4l4-4V2M2 14h5.5L14 7.5V2"/>"#,
            "tune" => r#"<path d="M1.5 8h2V4h2.5v8h2.5V4H11v4h3.5"/>"#,
            "via" => {
                r#"<path d="M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11M8 5.8a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4"/>"#
            }
            "zone" => r#"<path d="M2.5 5 8 2.5 13.5 6l-2 7.5H4zM5 7l5 5M7.5 5.5l4 4"/>"#,
            "part" => r#"<path d="M5 3.5h6v9H5zM2.5 5.5H5M2.5 8H5M2.5 10.5H5M11 5.5h2.5M11 8h2.5M11 10.5h2.5"/>"#,
            "measure" => r#"<path d="M2 10.5 10.5 2 14 5.5 5.5 14zM5 7.5l1.5 1.5M7.5 5 9 6.5"/>"#,
            "wire" => r#"<path d="M2 12.5h6v-9h6"/>"#,
            "bus" => r#"<path d="M2 13h5V4h7M2 11h3V2h9"/>"#,
            "label" => r#"<path d="M2.5 5h7l4 3-4 3h-7z"/>"#,
            "symbol" => r#"<path d="M4.5 3.5h7v9h-7zM2 6h2.5M2 10h2.5M11.5 8H14"/>"#,
            "power" => r#"<path d="M8 13V5M4.5 6.5 8 3l3.5 3.5"/>"#,
            "nc" => r#"<path d="m4 4 8 8M12 4l-8 8"/>"#,
            _ => r#"<path d="M2.5 3h11v10h-11zM2.5 6h11"/>"#,
        }
    }

    pub const ALIGN: [(&str, &str); 8] = [
        ("al-left", r#"<path d="M2.5 2v12M5 4.5h8v2.5H5zM5 9.5h5V12H5z"/>"#),
        ("al-centre", r#"<path d="M8 2v12M3.5 4.5h9V7h-9zM5 9.5h6V12H5z"/>"#),
        ("al-right", r#"<path d="M13.5 2v12M3 4.5h8V7H3zM6 9.5h5V12H6z"/>"#),
        ("al-top", r#"<path d="M2 2.5h12M4.5 5v8H7V5zM9.5 5v5H12V5z"/>"#),
        ("al-middle", r#"<path d="M2 8h12M4.5 3.5v9H7v-9zM9.5 5v6H12V5z"/>"#),
        ("al-bottom", r#"<path d="M2 13.5h12M4.5 3v8H7V3zM9.5 6v5H12V6z"/>"#),
        ("al-across", r#"<path d="M2.5 2v12M13.5 2v12M6.5 5h3v6h-3z"/>"#),
        ("al-down", r#"<path d="M2 2.5h12M2 13.5h12M5 6.5h6v3H5z"/>"#),
    ];
}

/// Takes the text colour of wherever it is put, which GPUI's own `svg` does not.
pub fn icon(body: &'static str) -> Canvas<()> {
    turned(body, 0.)
}

/// An icon turned about its middle, in degrees.
pub fn turned(body: &'static str, by: f32) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, (), window, cx| {
            let whole = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.35" stroke-linejoin="round" stroke-linecap="round">{body}</svg>"##
            );
            let (ink, scale) = (window.text_style().color, window.scale_factor());
            let turn = TransformationMatrix::unit()
                .translate(b.center().scale(scale))
                .rotate(radians(by.to_radians()))
                .translate(b.center().scale(-scale));
            // The bodies are our own, so one that fails to draw is only missing from the picture.
            let _ = window.paint_svg(b, body.into(), Some(whole.as_bytes()), turn, ink, cx);
        },
    )
    .size(px(16.))
    .flex_none()
}

/// Shows where the keyboard is. It is drawn inside, as a shadow outside would also fill whatever has
/// no colour of its own.
pub fn ring(t: &Theme) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), t.act).spread_radius(px(2.)).inset()]
}

/// The colour that fades in behind something under the pointer.
pub fn wash(colour: Hsla, radius: f32) -> impl IntoElement {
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

/// Asks what it scrolls in to show its parent once the keyboard gets there. The clear text
/// background is how the parent says so, as GPUI tells children nothing else of it.
fn asks_for_sight() -> impl IntoElement {
    canvas(
        |b, window, _| {
            if window.text_style().background_color.is_some() {
                window.request_autoscroll(b);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Fills something that scrolls, and moves it when the keyboard goes to a control out of sight.
pub fn follows(outer: Stateful<Div>, scroll: &ScrollHandle, body: impl IntoElement) -> Stateful<Div> {
    let own = scroll.clone();
    let drop_older = canvas(|_, window, _| _ = window.take_autoscroll(), |_, _, _, _| {});
    let follow = canvas(
        move |_, window, cx| {
            let last = window.use_keyed_state("in sight", cx, |_, _| None::<Point<Pixels>>);
            let wanted = window.take_autoscroll();
            let (room, at, most) = (own.bounds(), own.offset(), own.max_offset());
            let place = wanted.map(|b| b.origin - at);
            // Only on the way there, so that the wheel can still take it out of sight.
            if place == *last.read(cx) {
                return;
            }
            last.update(cx, |l, _| *l = place);
            let Some(b) = wanted else { return };
            let edge = px(8.);
            let by = |low: Pixels, high: Pixels, first: Pixels, end: Pixels| {
                if low < first {
                    first - low + edge
                } else if high > end {
                    end - high - edge
                } else {
                    px(0.)
                }
            };
            let mut to = at;
            if most.x > px(0.) {
                to.x += by(b.left(), b.right(), room.left(), room.right());
            }
            if most.y > px(0.) {
                to.y += by(b.top(), b.bottom(), room.top(), room.bottom());
            }
            if to != at {
                own.set_offset(to);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    );
    outer
        .track_scroll(scroll)
        .child(drop_older.absolute())
        .child(body)
        .child(follow.absolute())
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

struct Glide {
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    at: Option<Instant>,
    wide: Pixels,
}

fn mix(a: Bounds<Pixels>, b: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let f = |a: Pixels, b: Pixels| a + (b - a) * t;
    Bounds::new(
        point(f(a.origin.x, b.origin.x), f(a.origin.y, b.origin.y)),
        size(f(a.size.width, b.size.width), f(a.size.height, b.size.height)),
    )
}

/// Moves a highlight to `to`, given within a box this wide. A box that changes width, or a long
/// jump, puts it there at once, so it never trails behind.
fn slide(to: Bounds<Pixels>, wide: Pixels, window: &mut Window, cx: &mut App) -> Bounds<Pixels> {
    let state = window.use_keyed_state("glide", cx, |_, _| Glide {
        from: to,
        to,
        at: None,
        wide,
    });
    let calm = cx.reduce_motion();
    let (now, moving) = state.update(cx, |s, _| {
        let shown = |s: &Glide| {
            let t = s.at.map_or(1., |at| at.elapsed().as_secs_f32() / 0.28);
            (mix(s.from, s.to, GLIDE.sample(t.min(1.))), t < 1.)
        };
        if s.wide != wide || calm || (s.to.origin.y - to.origin.y).abs() > px(400.) {
            *s = Glide {
                from: to,
                to,
                at: None,
                wide,
            };
        } else if s.to != to {
            s.from = shown(s).0;
            s.to = to;
            s.at = Some(Instant::now());
        }
        shown(s)
    });
    if moving {
        window.request_animation_frame();
    }
    now
}

/// A box whose highlight slides behind the chosen child. Children are added after, in order.
pub fn glide(
    id: impl Into<ElementId>,
    on: Option<usize>,
    draw: impl Fn(Bounds<Pixels>, &mut Window) + 'static,
) -> Stateful<Div> {
    let spot = Rc::new(Cell::new(None));
    let seen = spot.clone();
    div()
        .relative()
        // The first child is the highlight itself.
        .on_children_prepainted(move |b, _, _| seen.set(on.and_then(|i| b.get(i + 1).copied())))
        .id(id)
        .child(
            canvas(
                |_, _, _| {},
                move |b, _, window, cx| {
                    if let Some(s) = spot.get() {
                        let rel = Bounds::new(s.origin - b.origin, s.size);
                        let now = slide(rel, b.size.width, window, cx);
                        draw(Bounds::new(now.origin + b.origin, now.size), window);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// The same highlight behind a row of a long list, which only draws the rows in sight.
pub fn glide_row(
    row: Option<usize>,
    height: f32,
    inset: f32,
    scroll: gpui::UniformListScrollHandle,
    draw: impl Fn(Bounds<Pixels>, &mut Window) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            let Some(row) = row else { return };
            let to = Bounds::new(
                point(px(inset), px(row as f32 * height)),
                size(b.size.width - px(inset * 2.), px(height)),
            );
            let now = slide(to, b.size.width, window, cx);
            let shift = point(px(0.), scroll.0.borrow().base_handle.offset().y);
            let at = Bounds::new(now.origin + b.origin + shift, now.size);
            window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |window| draw(at, window));
        },
    )
    .absolute()
    .inset_0()
}

pub fn plate(t: &Theme, colour: Hsla, radius: f32, edge: bool) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
    let line = t.line;
    let shade = (edge && !t.dark).then(|| BoxShadow::new(px(0.), px(1.), t.ink.opacity(0.16)).blur_radius(px(3.)));
    move |b, window| {
        if let Some(s) = &shade {
            window.paint_drop_shadows(b, px(radius).into(), std::slice::from_ref(s));
        }
        let q = fill(b, colour).corner_radii(px(radius));
        window.paint_quad(if edge {
            q.border_widths(px(1.)).border_color(line)
        } else {
            q
        });
    }
}

/// The line under the open tab.
pub fn underline(t: &Theme) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
    let act = t.act;
    move |b, window| {
        let line = Bounds::new(point(b.left(), b.bottom() - px(2.)), size(b.size.width, px(2.)));
        window.paint_quad(fill(line, act));
    }
}

pub struct Choice {
    pub name: SharedString,
    pub tip: Option<(SharedString, String)>,
}

pub fn choice(name: impl Into<SharedString>) -> Choice {
    Choice {
        name: name.into(),
        tip: None,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Seg {
    /// In a panel, in the toolbar, or in the title bar.
    Plain,
    Bar,
    Big,
    /// Plain, with every button as wide as the next.
    Wide,
}

/// Buttons of which one is on.
pub fn seg<V: 'static>(
    id: &'static str,
    kind: Seg,
    list: Vec<Choice>,
    on: Option<usize>,
    t: &Theme,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (high, pad, inner) = match kind {
        Seg::Big => (31., 14., 25.),
        Seg::Bar => (30., 10., 24.),
        _ => (29., 10., 23.),
    };
    let wide = kind == Seg::Wide;
    glide(id, on, plate(t, t.thumb, 6., true))
        .role(Role::RadioGroup)
        .flex()
        .flex_none()
        .h(px(high))
        .p(px(3.))
        .rounded(px(if kind == Seg::Big { 9. } else { 8. }))
        .when(matches!(kind, Seg::Big | Seg::Bar), |s| s.bg(t.panel).shadow(t.edge()))
        .when(matches!(kind, Seg::Plain | Seg::Wide), |s| s.bg(t.field))
        .children(list.into_iter().enumerate().map(|(i, c)| {
            let me = on == Some(i);
            let over = t.ink;
            let pick = pick.clone();
            press(i, c.name.clone(), t)
                .role(Role::RadioButton)
                .aria_toggled(if me { Toggled::True } else { Toggled::False })
                .h(px(inner))
                .rounded(px(6.))
                .justify_center()
                .when(wide, |s| s.flex_1())
                .when(!wide, |s| s.px(px(pad)))
                .text_color(if me { t.ink } else { t.ink3 })
                .when(me, |s| s.font_weight(FontWeight::MEDIUM))
                .hover(move |s| s.text_color(over))
                .when_some(c.tip, |s, (text, keys)| s.tooltip(tip(t, text, keys)))
                .on_click(cx.listener(move |this, _, window, cx| pick(this, i, window, cx)))
                .child(c.name)
        }))
}

/// A switch with its name to the left.
pub fn tick(id: impl Into<ElementId>, name: impl Into<SharedString>, on: bool, t: &Theme) -> Stateful<Div> {
    let name = name.into();
    let (track, knob_on, knob_off) = (t.line, t.act_ink, t.ink);
    let act = t.act;
    press(id, name.clone(), t)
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

/// A slider from 0 to 1. It moves by drag, by click, and by the arrow keys. `fills` is for a value
/// that is an amount, and not for one such as a hue.
pub fn slider<V: 'static>(
    id: impl Into<ElementId>,
    name: &'static str,
    value: f32,
    fills: bool,
    t: &Theme,
    cx: &mut Context<V>,
    set: impl Fn(&mut V, f32, &mut Window, &mut Context<V>) + 'static + Clone,
) -> Stateful<Div> {
    let (on, off, knob) = (t.ink2, t.line, t.ink);
    let view = cx.entity();
    let held = Rc::new(Cell::new(false));
    let by_key = set.clone();
    let shadow = ring(t);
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
                    // Kept between frames, as every change of value draws a new slider.
                    let held = window.use_keyed_state("held", cx, |_, _| held).read(cx).clone();
                    let room = b.size.width - px(14.);
                    let line = |w: Pixels| Bounds::new(point(b.left(), b.center().y - px(2.)), size(w, px(4.)));
                    window.paint_quad(fill(line(b.size.width), off).corner_radii(px(4.)));
                    if fills {
                        window.paint_quad(fill(line(room * value + px(7.)), on).corner_radii(px(4.)));
                    }
                    let grown = eased(
                        "knob",
                        if hit.is_hovered(window) || held.get() { 8. } else { 7. },
                        200,
                        POP,
                        window,
                        cx,
                    );
                    let c = point(b.left() + px(7.) + room * value, b.center().y);
                    let at = Bounds::centered_at(c, size(px(grown * 2.), px(grown * 2.)));
                    window.paint_quad(fill(at, knob).corner_radii(px(grown)));
                    let put = move |x: Pixels, window: &mut Window, cx: &mut App| {
                        let v = ((x - b.left() - px(7.)) / room).clamp(0., 1.);
                        view.update(cx, |this, cx| set(this, v, window, cx));
                    };
                    let (down, up, drag) = (held.clone(), held.clone(), put.clone());
                    window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
                        if phase.bubble() && hit.is_hovered(window) {
                            down.set(true);
                            put(e.position.x, window, cx);
                        }
                    });
                    window.on_mouse_event(move |e: &gpui::MouseMoveEvent, _, window, cx| {
                        if held.get() {
                            drag(e.position.x, window, cx);
                        }
                    });
                    window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, _| up.set(false));
                },
            )
            .size_full(),
        )
}

struct Tip {
    theme: Theme,
    text: SharedString,
    keys: String,
}

/// Where the mouse was last pressed.
#[derive(Default)]
pub struct Pressed(pub Point<Pixels>);

impl Global for Pressed {}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.theme;
        // A button that was just pressed needs no more explaining, and may have opened a menu here.
        if cx.default_global::<Pressed>().0 == window.mouse_position() {
            return div();
        }
        div().pt(px(6.)).pl(px(2.)).child(
            div()
                .flex()
                .gap(px(10.))
                .px(px(11.))
                .py(px(6.))
                .max_w(px(320.))
                .bg(t.float)
                .rounded(px(10.))
                .shadow(t.lift())
                .text_color(t.ink)
                .text_size(px(12.5))
                .line_height(px(17.5))
                .child(self.text.clone())
                .when(!self.keys.is_empty(), |s| {
                    s.child(div().text_color(t.ink3).child(self.keys.clone()))
                }),
        )
    }
}

pub fn tip(
    t: &Theme,
    text: impl Into<SharedString>,
    keys: String,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (theme, text) = (t.clone(), text.into());
    move |_, cx| {
        let (theme, text, keys) = (theme.clone(), text.clone(), keys.clone());
        cx.new(|_| Tip { theme, text, keys }).into()
    }
}

/// A box to type in.
pub fn field(state: &Entity<InputState>, t: &Theme, window: &Window, cx: &App) -> Div {
    let focused = gpui::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
    let over = t.pick;
    div()
        .flex()
        .items_center()
        .h(px(27.))
        .px(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(if focused { t.act } else { t.line })
        .bg(t.field)
        .when(!focused, |s| s.hover(move |s| s.bg(over)))
        .child(Input::new(state))
}

/// Opens something from a button, which is told where the button is.
pub fn opens<V: 'static>(
    button: Stateful<Div>,
    cx: &mut Context<V>,
    open: impl Fn(&mut V, Rect, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let spot = Rc::new(Cell::new(Rect::default()));
    let seen = spot.clone();
    button
        .child(
            canvas(move |b, _, _| seen.set(rect(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .on_click(cx.listener(move |this, _, window, cx| open(this, spot.get(), window, cx)))
}

pub fn rect(b: Bounds<Pixels>) -> Rect {
    Rect::new(
        b.origin.x.into(),
        b.origin.y.into(),
        b.size.width.into(),
        b.size.height.into(),
    )
}

/// A button that shows a value and opens the list to choose it from.
pub fn chooser(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    t: &Theme,
) -> Stateful<Div> {
    let over = t.ink;
    press(id, name, t)
        .role(Role::ComboBox)
        .min_w_0()
        .flex_shrink_1()
        .gap(px(3.))
        .rounded(px(6.))
        .hover(move |s| s.text_color(over))
        .child(div().min_w_0().truncate().child(value.into()))
        .child(icon(icons::CARET).size(px(14.)))
}
