//! How things move: the curves, and how far along a movement is.

use std::time::{Duration, Instant};

use gpui::{App, Bounds, ElementId, Pixels, Window, point, size};
use gpui_base::motion::{Easing, Transition, transition};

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

pub(crate) fn mix(a: Bounds<Pixels>, bounds: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let f = |a: Pixels, b: Pixels| a + (b - a) * t;
    Bounds::new(
        point(f(a.origin.x, bounds.origin.x), f(a.origin.y, bounds.origin.y)),
        size(f(a.size.width, bounds.size.width), f(a.size.height, bounds.size.height)),
    )
}
