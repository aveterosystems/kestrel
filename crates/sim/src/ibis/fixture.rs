//! A driver into the load its own waveforms were taken with: L_fixture from the die, then C_fixture to ground and
//! R_fixture to V_fixture, as the IBIS specification draws it. R_dut, L_dut and C_dut are left out, as KiCad's
//! kibis.cpp does.

use super::buffer::volts_at;
use super::die::Die;
use super::{Buffer, Corner, Model, Switching, Waveform};

/// A driver has to give back its own waveforms within this share of their swing: docs/SIGNALS.md, step 8.
pub const OWN_WITHIN: f64 = 0.02;

/// Steps over the length of a waveform when a driver is sent into its load.
const STEPS: usize = 4000;

/// The current from the die into the load of a waveform at even moments, while the die follows the waveform.
pub(super) fn into_load(waveform: &Waveform, corner: Corner, times: &[f64]) -> Vec<f64> {
    let (r, v) = (waveform.r_fixture, corner.of(waveform.v_fixture));
    let (l, c) = (waveform.l_fixture.max(0.0), waveform.c_fixture.max(0.0));
    let die = |seconds: f64| volts_at(waveform, corner, seconds);
    if l.is_nan() || l <= 0.0 {
        let one = |&seconds: &f64| {
            let (volts, slope) = die(seconds);
            c * slope + (volts - v) / r
        };
        return times.iter().map(one).collect();
    }
    // The current in L_fixture and the voltage over C_fixture, at rest at first.
    let (start, _) = die(times[0]);
    let mut current = (start - v) / r;
    let mut node = start;
    let mut out = vec![current];
    for pair in times.windows(2) {
        let step = pair[1] - pair[0];
        let pushes = die(pair[0]).0 + die(pair[1]).0;
        if c > 0.0 {
            (current, node) = trapezia_lc(current, node, die(pair[1]).0, die(pair[0]).0, [l, c, r, v], step);
        } else {
            // L·di/dt = die − v − r·i
            let k = 2.0 * l / step;
            current = (current * (k - r) + pushes - 2.0 * v) / (k + r);
        }
        out.push(current);
    }
    out
}

/// One step of L_fixture and C_fixture with R_fixture, by the rule of trapezia.
fn trapezia_lc(
    current: f64,
    node: f64,
    die_now: f64,
    die_before: f64,
    [l, c, r, v]: [f64; 4],
    step: f64,
) -> (f64, f64) {
    // x' = A·x + b with x = (i, node): i' = (die − node)/l, node' = (i − (node − v)/r)/c.
    let a = [[0.0, -1.0 / l], [1.0 / c, -1.0 / (r * c)]];
    let b = |die: f64| [die / l, v / (r * c)];
    let h = step / 2.0;
    let x = [current, node];
    let (b0, b1) = (b(die_before), b(die_now));
    let rhs = [0, 1].map(|row| x[row] + h * (a[row][0] * x[0] + a[row][1] * x[1]) + h * (b0[row] + b1[row]));
    let m = [[1.0 - h * a[0][0], -h * a[0][1]], [-h * a[1][0], 1.0 - h * a[1][1]]];
    let determinant = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    (
        (rhs[0] * m[1][1] - m[0][1] * rhs[1]) / determinant,
        (m[0][0] * rhs[1] - m[1][0] * rhs[0]) / determinant,
    )
}

/// A driver of a model sent into the load of one of its own waveforms: seconds, and volts at the die. `None` if the
/// model can't drive, or has no such waveform.
pub fn into_fixture(model: &Model, corner: Corner, is_rising: bool, which: usize) -> Option<Vec<(f64, f64)>> {
    let buffer = Buffer::new(model, corner);
    let switching = Switching::new(model, &buffer, corner, is_rising)?;
    let waveform = if is_rising { &model.rising } else { &model.falling }.get(which)?;
    let (first, last) = (waveform.rows.first()?.0, waveform.rows.last()?.0);
    let step = (last - first) / STEPS as f64;
    let package = [0.0, waveform.l_fixture.max(0.0), waveform.c_fixture.max(0.0)];
    let mut die = Die::new(buffer, Some(switching), package, step);
    let g = 1.0 / waveform.r_fixture;
    let j = corner.of(waveform.v_fixture) * g;
    // A table that folds back can rest at more than one voltage, so the search starts where the waveform does.
    die.hold(volts_at(waveform, corner, first).0);
    die.rest(g, j);
    let mut out = vec![(first, die.volts()[0])];
    for n in 1..=STEPS {
        let seconds = first + step * n as f64;
        die.go_on(seconds - first, g, j);
        out.push((seconds, die.volts()[0]));
    }
    Some(out)
}

/// How far a driver is from its own waveforms of one edge, each into its own load: the largest difference at any moment
/// as a share of that waveform's swing. More than [`OWN_WITHIN`] means that the file's tables contradict each other,
/// and that no edge of it can be relied on. `None` if the model can't drive, or has no waveforms.
pub fn off_own_waveforms(model: &Model, corner: Corner, is_rising: bool) -> Option<f64> {
    let waveforms = if is_rising { &model.rising } else { &model.falling };
    let share = |(which, waveform): (usize, &Waveform)| {
        let ours = into_fixture(model, corner, is_rising, which)?;
        let volts = waveform.rows.iter().map(|(_, volts)| corner.of(*volts));
        let (low, high) = volts.fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)));
        let off = ours.iter().map(|&(t, v)| (v - volts_at(waveform, corner, t).0).abs());
        Some(off.fold(0.0, f64::max) / (high - low).max(1e-3))
    };
    waveforms.iter().enumerate().filter_map(share).reduce(f64::max)
}
