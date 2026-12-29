//! How things move: the curves, and how far along a movement is.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, IntoElement, ParentElement, Pixels, SharedString, Styled, Task,
    Window, div, point, px, size,
};
use gpui_base::motion::{Easing, MotionReveal, Transition, transition};

/// How panels settle, how highlights glide, and how windows pop, as in the mockup.
pub(crate) const EASE: Easing = bezier(0.2, 0.8, 0.2, 1.);
pub(super) const GLIDE: Easing = bezier(0.3, 1.2, 0.4, 1.);
pub(crate) const POP: Easing = bezier(0.3, 1.35, 0.5, 1.);
pub(crate) const SWAP: Easing = bezier(0.3, 0.7, 0.2, 1.);

const fn bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Easing {
    Easing::CubicBezier { x1, y1, x2, y2 }
}

pub(crate) fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A number that eases to each new target. Reduced motion makes it jump.
pub(crate) fn eased(
    id: impl Into<ElementId>,
    to: f32,
    time: u64,
    ease: Easing,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(id.into(), to, Transition::new(ms(time)).easing(ease), window, cx)
}

/// How far through a timed change we are, from 0 to 1, asking for another frame until it ends.
pub(crate) fn progress(since: Instant, time: u64, window: &Window, cx: &App) -> f32 {
    let t = since.elapsed().as_secs_f32() * 1000. / time as f32;
    if t >= 1. || cx.reduce_motion() {
        return 1.;
    }
    window.request_animation_frame();
    t
}

/// Has something new come up into its place and fade in, from when it is first drawn under this name.
pub(crate) fn arriving(name: &str, what: Div, window: &mut Window, cx: &mut App) -> Div {
    let key = SharedString::from(format!("arrives {name}"));
    let since = *window.use_keyed_state(key, cx, |_, _| Instant::now()).read(cx);
    let there = EASE.sample(progress(since, 220, window, cx)).clamp(0., 1.);
    what.relative().top(px(6. * (1. - there))).opacity(there)
}

/// Opens and shuts what is under a line, from the height it has. `None` while it is shut, when nothing of it is made.
pub(crate) fn unfolding<V: 'static>(
    name: &str,
    is_open: bool,
    window: &mut Window,
    cx: &mut Context<V>,
    inside: impl FnOnce(&mut Window, &mut Context<V>) -> AnyElement,
) -> Option<MotionReveal> {
    let key = |what: &str| SharedString::from(format!("{what} {name}"));
    let open = eased(key("unfolds"), f32::from(u8::from(is_open)), 260, EASE, window, cx);
    (open > 0.).then(|| {
        // Without a width of its own it would be as wide as its longest line, and cut off.
        let inside = div().w_full().child(inside(window, cx));
        MotionReveal::new(key("fold"), open, inside.into_any_element())
    })
}

/// Draws the view again after a rest, for what moves so calmly that it needs fewer pictures than the screen can show.
pub(crate) fn again_after(rest: Duration, key: &'static str, window: &mut Window, cx: &mut App) {
    let rests = window.use_keyed_state(key, cx, |_, _| None::<Task<()>>);
    rests.update(cx, |task, cx| {
        if task.is_none() {
            *task = Some(cx.spawn(async move |rests, cx| {
                cx.background_executor().timer(rest).await;
                // Fails only once nothing moves any more.
                let _ = rests.update(cx, |task, cx| {
                    *task = None;
                    cx.notify();
                });
            }));
        }
    });
}

pub(crate) fn mix(a: Bounds<Pixels>, bounds: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let f = |a: Pixels, b: Pixels| a + (b - a) * t;
    Bounds::new(
        point(f(a.origin.x, bounds.origin.x), f(a.origin.y, bounds.origin.y)),
        size(f(a.size.width, bounds.size.width), f(a.size.height, bounds.size.height)),
    )
}
