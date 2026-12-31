//! A stretch of coupled lines with a step sent down one of them: what each line shows at its near and its far end.
//!
//! Exact for lossless lines of any coupling. The lines are taken apart into modes that each travel at their own speed
//! (Paul, *Analysis of Multiconductor Transmission Lines*, 2nd ed., Wiley, 2008, chapter 7, the solution by modes in
//! the frequency domain), every end is held by a resistance equal to its own line's impedance, as Bogatin's
//! crosstalk takes it (*Signal and Power Integrity — Simplified*, 3rd ed., 2018, chapter 10), and the answer at every
//! frequency is turned into time by the FFT. Unlike the coefficients of [`Crosstalk`](super::Crosstalk) it holds where
//! the lines are strongly coupled, and counts what the other lines in the cut pass on.

use std::f64::consts::TAU;

use rustfft::{FftPlanner, num_complex::Complex};

use super::dense::{Square, cholesky, eigen};

/// The largest voltage each line shows at each end, as a share of the step sent down the loud line. Signed.
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    pub near: Vec<f64>,
    pub far: Vec<f64>,
}

/// Samples in each rise time.
const STEPS_IN_RISE: f64 = 64.0;

/// For the lines of a cross-section, per metre, a stretch `metres` long, and a step on `loud` that rises evenly in
/// `rise` seconds. `None` when the matrices are not those of lines.
pub fn step_noise(
    capacitance: &[Vec<f64>],
    inductance: &[Vec<f64>],
    loud: usize,
    metres: f64,
    rise: f64,
) -> Option<Noise> {
    let modes = Modes::new(capacitance, inductance)?;
    let count = modes.size();
    if loud >= count || metres <= 0.0 || rise <= 0.0 {
        return None;
    }
    let step = rise / STEPS_IN_RISE;
    let slowest = modes.delays.iter().copied().fold(0.0, f64::max);
    // Long enough for what bounces between the ends to have died away before the window wraps round: on the cases of
    // `tests/noise.rs` sixteen trips gave the same peaks to four places.
    let window = 6.0 * metres * slowest + 8.0 * rise;
    let samples = ((window / step).ceil() as usize).next_power_of_two().max(1024);
    let pulse = spectrum(samples, step, rise);
    let mut ends = vec![vec![Complex::default(); samples]; 2 * count];
    for k in 0..=samples / 2 {
        let omega = TAU * k as f64 / (samples as f64 * step);
        let [near, far] = modes.ends(omega, loud, metres)?;
        for i in 0..count {
            for (place, value) in [(i, near[i]), (count + i, far[i])] {
                ends[place][k] = value * pulse[k];
                if k > 0 && k < samples - k {
                    ends[place][samples - k] = (value * pulse[k]).conj();
                }
            }
        }
    }
    let inverse = FftPlanner::new().plan_fft_inverse(samples);
    let peaks: Vec<f64> = ends
        .into_iter()
        .map(|mut wave| {
            inverse.process(&mut wave);
            peak(&wave, step / samples as f64)
        })
        .collect();
    Some(Noise {
        near: peaks[..count].to_vec(),
        far: peaks[count..].to_vec(),
    })
}

/// The lines taken apart into modes: voltages `V = T_V m` and currents `I = T_I m` of a wave going forward.
struct Modes {
    voltages: Square,
    currents: Square,
    /// Seconds per metre of each mode.
    delays: Vec<f64>,
    /// Ohms that hold each end of each line, those of the line by itself in the cut.
    ends: Vec<f64>,
}

impl Modes {
    /// With `L = U Uᵀ`, `Uᵀ C U = Q Λ Qᵀ` gives `T_V = U Q`, `T_I = U⁻ᵀ Q Λ^½` and the impedance matrix
    /// `T_V T_I⁻¹ = U Q Λ^-½ Qᵀ Uᵀ`. Each eigenvalue is a mode's delay squared.
    fn new(capacitance: &[Vec<f64>], inductance: &[Vec<f64>]) -> Option<Self> {
        let size = capacitance.len();
        let square = |m: &[Vec<f64>]| Square::from_fn(size, |i, j| m[i][j]);
        let root = cholesky(&square(inductance))?;
        let middle = root.transposed().times(&square(capacitance)).times(&root).symmetric();
        let (values, turn) = eigen(&middle);
        if values.iter().any(|v| *v <= 0.0) {
            return None;
        }
        let delays: Vec<f64> = values.iter().map(|v| v.sqrt()).collect();
        let voltages = root.times(&turn);
        let scaled = Square::from_fn(size, |i, k| turn.at(i, k) * delays[k]);
        let currents = root.clone().inverse()?.transposed().times(&scaled);
        let characteristic = voltages
            .times(&Square::from_fn(size, |k, j| f64::from(u8::from(k == j)) / delays[k]))
            .times(&voltages.transposed());
        Some(Self {
            ends: (0..size).map(|i| characteristic.at(i, i)).collect(),
            voltages,
            currents,
            delays,
        })
    }

    fn size(&self) -> usize {
        self.delays.len()
    }

    /// Voltages at the near and the far end for a source of two volts behind the loud line's resistance, which sends
    /// a step of one down a line by itself.
    fn ends(&self, omega: f64, loud: usize, metres: f64) -> Option<[Vec<Complex<f64>>; 2]> {
        let n = self.size();
        let travel: Vec<Complex<f64>> = self
            .delays
            .iter()
            .map(|d| Complex::from_polar(1.0, -omega * d * metres))
            .collect();
        let (tv, ti) = (&self.voltages, &self.currents);
        let mut system = vec![vec![Complex::default(); 2 * n]; 2 * n];
        let mut right = vec![Complex::default(); 2 * n];
        right[loud] = Complex::from(2.0);
        for i in 0..n {
            let r = self.ends[i];
            for k in 0..n {
                // At the near end V + R I is the source, at the far end V - R I is nought.
                system[i][k] = Complex::from(tv.at(i, k) + r * ti.at(i, k));
                system[i][n + k] = Complex::from(tv.at(i, k) - r * ti.at(i, k));
                system[n + i][k] = travel[k] * (tv.at(i, k) - r * ti.at(i, k));
                system[n + i][n + k] = (tv.at(i, k) + r * ti.at(i, k)) / travel[k];
            }
        }
        let waves = solve(system, right)?;
        let voltage = |forward: &dyn Fn(usize) -> Complex<f64>, back: &dyn Fn(usize) -> Complex<f64>| {
            (0..n)
                .map(|i| (0..n).map(|k| (forward(k) + back(k)) * tv.at(i, k)).sum())
                .collect::<Vec<Complex<f64>>>()
        };
        let near = voltage(&|k| waves[k], &|k| waves[n + k]);
        let far = voltage(&|k| waves[k] * travel[k], &|k| waves[n + k] / travel[k]);
        Some([near, far])
    }
}

/// The spectrum of a pulse of one over the rise time that lasts the rise time, of which a step that rises evenly is
/// the sum. As the pulse itself and not its samples, so that delays between two samples do not ring.
fn spectrum(samples: usize, step: f64, rise: f64) -> Vec<Complex<f64>> {
    let at = |k: usize| {
        let half = std::f64::consts::PI * k as f64 / (samples as f64 * step) * rise;
        let sinc = if half == 0.0 { 1.0 } else { half.sin() / half };
        Complex::from_polar(sinc / step, -half)
    };
    (0..samples).map(at).collect()
}

/// The largest value of the step's answer, which sums the pulse's answer. `scale` turns the inverse FFT into it.
fn peak(wave: &[Complex<f64>], scale: f64) -> f64 {
    let mut sum = 0.0;
    let mut most: f64 = 0.0;
    for value in wave {
        sum += value.re * scale;
        if sum.abs() > most.abs() {
            most = sum;
        }
    }
    most
}

/// Gaussian elimination with the largest pivot in each column. `None` when the system has no single answer.
fn solve(mut rows: Vec<Vec<Complex<f64>>>, mut right: Vec<Complex<f64>>) -> Option<Vec<Complex<f64>>> {
    let n = right.len();
    for column in 0..n {
        let pivot = (column..n).max_by(|&a, &b| rows[a][column].norm().total_cmp(&rows[b][column].norm()))?;
        if rows[pivot][column].norm() == 0.0 {
            return None;
        }
        rows.swap(column, pivot);
        right.swap(column, pivot);
        for row in column + 1..n {
            let share = rows[row][column] / rows[column][column];
            for k in column..n {
                let above = rows[column][k];
                rows[row][k] -= share * above;
            }
            let above = right[column];
            right[row] -= share * above;
        }
    }
    let mut out = vec![Complex::default(); n];
    for row in (0..n).rev() {
        let known: Complex<f64> = (row + 1..n).map(|k| rows[row][k] * out[k]).sum();
        out[row] = (right[row] - known) / rows[row][row];
    }
    Some(out)
}
