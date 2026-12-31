//! The figures along the sides of a plot: round steps of 1, 2 or 5, powers of ten on a log scale,
//! and phases unwrapped so that they don't jump a whole turn.

use ecad_spice::engineering;

/// A round figure of the scale without its trailing zeros, such as `10 kHz`.
pub(super) fn round(value: f64, unit: &str) -> String {
    let words = engineering(value, unit);
    let Some((figure, rest)) = words.split_once(' ') else {
        return words;
    };
    let figure = if figure.contains('.') {
        figure.trim_end_matches('0').trim_end_matches('.')
    } else {
        figure
    };
    format!("{figure} {rest}")
}

/// Phases in degrees without the jumps of a whole turn where they pass ±180°.
pub(super) fn unwrap(phases: &mut [f64]) {
    let mut turns = 0.;
    for at in 1..phases.len() {
        let step = phases[at] + turns - phases[at - 1];
        turns -= 360. * (step / 360.).round();
        phases[at] += turns;
    }
}

/// Round figures from `low` to `high`, steps of 1, 2 or 5 that give three to six of them.
pub(super) fn ticks(low: f64, high: f64) -> Vec<f64> {
    let span = high - low;
    if span <= 0. || !span.is_finite() {
        return vec![low];
    }
    let decade = 10f64.powf((span / 4.).log10().floor());
    let step = [1., 2., 5., 10.]
        .map(|by| by * decade)
        .into_iter()
        .find(|step| span / step <= 5.)
        .unwrap_or(10. * decade);
    let first = (low / step).ceil() as i64;
    let last = (high / step).floor() as i64;
    (first..=last)
        .map(|n| n as f64 * step)
        .map(|v| if v.abs() < step * 1e-9 { 0. } else { v })
        .collect()
}

/// The powers of ten from `low` to `high`.
pub(super) fn decades(low: f64, high: f64) -> Vec<f64> {
    let (first, last) = (low.log10().ceil() as i32, high.log10().floor() as i32);
    (first..=last).map(|power| 10f64.powi(power)).collect()
}
