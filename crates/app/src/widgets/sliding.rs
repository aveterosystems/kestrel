//! The mark behind or under what is chosen, which slides when the choice changes.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{
    App, Bounds, BoxShadow, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Stateful,
    Styled, Window, canvas, div, fill, point, px, size,
};

use crate::{
    theme::Theme,
    widgets::motion::{GLIDE, mix},
};

/// A mark on its way to what was chosen.
struct Glide {
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
    at: Option<Instant>,
    wide: Pixels,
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
pub(crate) fn glide(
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
pub(crate) fn glide_row(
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

pub(crate) fn plate(
    theme: &Theme,
    colour: Hsla,
    radius: f32,
    edge: bool,
) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
    let line = theme.line;
    let shade =
        (edge && !theme.dark).then(|| BoxShadow::new(px(0.), px(1.), theme.ink.opacity(0.16)).blur_radius(px(3.)));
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
pub(crate) fn underline(theme: &Theme) -> impl Fn(Bounds<Pixels>, &mut Window) + 'static {
    let act = theme.act;
    move |b, window| {
        let line = Bounds::new(point(b.left(), b.bottom() - px(2.)), size(b.size.width, px(2.)));
        window.paint_quad(fill(line, act));
    }
}
