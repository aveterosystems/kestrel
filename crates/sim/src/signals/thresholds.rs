//! A waveform at a receiver against the receiver's own thresholds, Vinl and Vinh.
//!
//! An edge has switched once it is past the far threshold and stays there: a rising edge above Vinh, a falling one
//! below Vinl. It meets the thresholds if, once past, it never rings back into the band between them, which is what
//! would make the receiver see two edges (H. Johnson and M. Graham, High-Speed Digital Design, 1993, section 4.3).

use crate::ibis::{Corner, Model};

/// Where a receiver without figures of its own switches, in volts: those of TTL that the IBIS specification assumes.
pub const VINL: f64 = 0.8;
pub const VINH: f64 = 2.0;

/// The volts below which a receiver reads low, and above which it reads high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    pub low: f64,
    pub high: f64,
}

/// What an edge did at a receiver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// Volts past where it comes to rest after the edge, and past where it was before it, the wrong way.
    pub overshoot: f64,
    pub undershoot: f64,
    /// The volts it rang back towards the band once past the far threshold. Negative while it stays clear.
    pub ringback: f64,
    /// Seconds after the driver began to switch when it crossed the near threshold first and the far one last.
    pub crossings: Option<[f64; 2]>,
    /// Volts per second from one threshold to the other.
    pub slew: f64,
    /// Whether it got past the far threshold and stayed there.
    pub meets: bool,
}

impl Thresholds {
    /// Those of a model at a corner, or of TTL where it has none.
    pub fn of(model: &Model, corner: Corner) -> Self {
        let low = corner.of(model.vinl);
        let high = corner.of(model.vinh);
        match (low.is_finite(), high.is_finite()) {
            (true, true) if low < high => Self { low, high },
            _ => Self { low: VINL, high: VINH },
        }
    }

    /// An edge in volts at every step, the first so many seconds after the driver began to switch, against these
    /// thresholds. `levels` are where all rests before the edge and after it.
    pub fn judge(&self, volts: &[f32], first: f64, step: f64, levels: [f64; 2]) -> Verdict {
        let is_rising = levels[1] >= levels[0];
        // Turned over for a falling edge, so that it rises and the far threshold is the higher one.
        let sign = if is_rising { 1.0 } else { -1.0 };
        let (near, far) = if is_rising {
            (self.low, self.high)
        } else {
            (-self.high, -self.low)
        };
        let up: Vec<f64> = volts.iter().map(|v| sign * f64::from(*v)).collect();
        let (from, to) = (sign * levels[0], sign * levels[1]);
        let seconds = |n: usize| first + step * n as f64;
        let highest = up.iter().copied().fold(f64::MIN, f64::max);
        let lowest = up.iter().copied().fold(f64::MAX, f64::min);
        let first_near = up.iter().position(|v| *v >= near);
        let first_far = up.iter().position(|v| *v >= far);
        let last_below = up.iter().rposition(|v| *v < far);
        let settled = match (first_far, last_below) {
            (Some(_), Some(n)) if n + 1 < up.len() => Some(n + 1),
            (Some(n), None) => Some(n),
            _ => None,
        };
        let after_far = first_far.map_or(f64::MIN, |n| up[n..].iter().copied().fold(f64::MAX, f64::min));
        let crossings = first_near
            .zip(settled)
            .map(|(a, b)| [crossing(&up, a, near, seconds), crossing(&up, b, far, seconds)]);
        let slew = crossings.map_or(0.0, |[a, b]| if b > a { (far - near) / (b - a) } else { 0.0 });
        Verdict {
            overshoot: (highest - to).max(0.0),
            undershoot: (from - lowest).max(0.0),
            ringback: if first_far.is_some() { far - after_far } else { f64::NAN },
            crossings,
            slew,
            meets: settled.is_some() && after_far >= far,
        }
    }
}

/// When the voltage got to a level, between the step before `at` and `at`.
fn crossing(up: &[f64], at: usize, level: f64, seconds: impl Fn(usize) -> f64) -> f64 {
    if at == 0 {
        return seconds(0);
    }
    let (before, after) = (up[at - 1], up[at]);
    let share = if after > before {
        (level - before) / (after - before)
    } else {
        1.0
    };
    seconds(at - 1) + (seconds(at) - seconds(at - 1)) * share.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: Thresholds = Thresholds { low: 0.8, high: 2.0 };

    fn ramp(points: &[(f64, f64)]) -> Vec<f32> {
        (0..=1000)
            .map(|n| {
                let t = n as f64 * 1e-12;
                let at = points.partition_point(|(x, _)| *x <= t).clamp(1, points.len() - 1);
                let ((t0, v0), (t1, v1)) = (points[at - 1], points[at]);
                (v0 + (v1 - v0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)) as f32
            })
            .collect()
    }

    #[test]
    fn a_clean_edge_meets_its_thresholds_with_its_slew() {
        // 0 to 3.3 V over 330 ps: 10 mV per ps.
        let verdict = LEVELS.judge(
            &ramp(&[(0.0, 0.0), (330e-12, 3.3), (1e-9, 3.3)]),
            0.0,
            1e-12,
            [0.0, 3.3],
        );
        assert!(verdict.meets && verdict.overshoot < 1e-6 && verdict.undershoot < 1e-6);
        let [near, far] = verdict.crossings.unwrap();
        assert!(
            (near - 80e-12).abs() < 1e-14 && (far - 200e-12).abs() < 1e-14,
            "{near:e} {far:e}"
        );
        assert!((verdict.slew - 1e10).abs() < 1e6, "{}", verdict.slew);
    }

    #[test]
    fn ringing_back_into_the_band_fails_and_is_measured() {
        let points = [(0.0, 0.0), (200e-12, 3.9), (400e-12, 1.7), (600e-12, 3.3), (1e-9, 3.3)];
        let verdict = LEVELS.judge(&ramp(&points), 0.0, 1e-12, [0.0, 3.3]);
        assert!(!verdict.meets);
        assert!(
            (verdict.overshoot - 0.6).abs() < 1e-5 && (verdict.ringback - 0.3).abs() < 1e-5,
            "{verdict:?}"
        );
        // It is past Vinh for good once it rises from 1.7 V again, 1.6 V in 200 ps: 2.0 V at 437.5 ps.
        assert!((verdict.crossings.unwrap()[1] - 437.5e-12).abs() < 1e-14, "{verdict:?}");
    }

    #[test]
    fn a_falling_edge_is_judged_against_vinl() {
        let points = [(0.0, 3.3), (300e-12, -0.4), (500e-12, 0.0), (1e-9, 0.0)];
        let verdict = LEVELS.judge(&ramp(&points), 0.0, 1e-12, [3.3, 0.0]);
        assert!(verdict.meets && (verdict.overshoot - 0.4).abs() < 1e-5, "{verdict:?}");
        let [near, far] = verdict.crossings.unwrap();
        assert!(
            near < far && (far - 300e-12 * 2.5 / 3.7).abs() < 1e-14,
            "{near:e} {far:e}"
        );
    }

    #[test]
    fn an_edge_that_never_gets_there_does_not_meet() {
        let verdict = LEVELS.judge(
            &ramp(&[(0.0, 0.0), (300e-12, 1.5), (1e-9, 1.5)]),
            0.0,
            1e-12,
            [0.0, 1.5],
        );
        assert!(!verdict.meets && verdict.crossings.is_none() && verdict.ringback.is_nan());
    }
}
