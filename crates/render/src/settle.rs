//! Lets things come, go and travel softly from one frame to the next.

/// Seconds light takes to reach the far end of a net, and for things to settle after a change.
const TRAVEL: f64 = 0.62;
const SETTLE: f64 = 0.055;

/// Moves values on by the time since the last frame.
pub(crate) struct Settle {
    step: f32,
    /// Whether anything is still on its way.
    pub busy: bool,
}

impl Settle {
    /// `last` becomes `now`. Without a time everything arrives at once.
    pub(crate) fn since(last: &mut Option<f64>, now: Option<f64>) -> Self {
        let step = match (*last, now) {
            (Some(a), Some(b)) => (1.0 - (-(b - a).max(0.0) / SETTLE).exp()) as f32,
            _ => 1.0,
        };
        *last = now;
        Self { step, busy: false }
    }

    pub(crate) fn ease(&mut self, value: &mut f32, to: f32) {
        *value += (to - *value) * self.step;
        if (*value - to).abs() < 0.004 {
            *value = to;
        } else {
            self.busy = true;
        }
    }

    /// Lets something come or go.
    pub(crate) fn show(&mut self, value: &mut f32, on: bool) {
        self.ease(value, if on { 1.0 } else { 0.0 });
    }
}

/// How far light that set out at `from` has come, from 0 to 1.
pub(crate) fn front(from: Option<f64>, now: Option<f64>) -> f32 {
    match (from, now) {
        (Some(a), Some(b)) => ((b - a) / TRAVEL).clamp(0.0, 1.0) as f32,
        _ => 1.0,
    }
}
