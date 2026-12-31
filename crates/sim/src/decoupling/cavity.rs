//! A pair of rectangular planes as a cavity with two walls of metal and four open sides.
//!
//! The impedance between two ports is a double sum over the modes of the cavity (M. Xu, H. Wang and T. H. Hubing,
//! "Application of the cavity model to lossy power-return plane structures in printed circuit boards", IEEE Trans. Adv.
//! Packaging 26, 2003, equations 1 and 2, after G.-T. Lei, R. W. Techentin and B. K. Gilbert, IEEE Trans. MTT 47,
//! 1999). Loss in the insulation and in the copper make the wave number complex.

use std::f64::consts::PI;

use complex_bessel::Complex;

use crate::impedance::ELECTRIC;

/// Henries per metre of empty space.
const MAGNETIC: f64 = 4e-7 * PI;
/// Metres per second.
const LIGHT: f64 = 299_792_458.0;
/// Siemens per metre of copper at 20 °C, as the rest of the crate takes it.
pub const COPPER: f64 = 1.0 / 1.7241e-8;

/// The sum of modes far above the highest frequency changes little with frequency. Modes up to this many times its
/// wave number are summed at each frequency; the rest are taken as they are at none.
const DYNAMIC: f64 = 40.0;
/// Each port's factor falls as the square of the mode once the mode is this many times shorter than the port.
const STATIC: f64 = 20.0;

/// Two planes of `a` by `b` metres, `d` apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cavity {
    pub a: f64,
    pub b: f64,
    pub d: f64,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// Of the planes, in siemens per metre. Infinite leaves their loss out.
    pub conductivity: f64,
}

/// A square port between the planes, in metres from their corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    pub x: f64,
    pub y: f64,
    /// A via of radius r is a square of the same area, √π·r (Xu and others, IEEE EMC Symposium 2000).
    pub side: f64,
}

impl Cavity {
    /// What the planes hold between them at low frequency.
    pub fn farads(&self) -> f64 {
        ELECTRIC * self.permittivity * self.a * self.b / self.d
    }

    /// The frequencies at which the planes resonate, below `highest`, lowest first: c/(2√εr)·√((m/a)² + (n/b)²).
    pub fn resonances(&self, highest: f64) -> Vec<f64> {
        let speed = LIGHT / self.permittivity.sqrt();
        let most = |side: f64| (2.0 * highest * side / speed).ceil() as usize;
        let mut all = vec![];
        for m in 0..=most(self.a) {
            for n in 0..=most(self.b) {
                let f = speed / 2.0 * ((m as f64 / self.a).powi(2) + (n as f64 / self.b).powi(2)).sqrt();
                if (m, n) != (0, 0) && f < highest {
                    all.push(f);
                }
            }
        }
        all.sort_by(f64::total_cmp);
        all
    }

    /// The lowest of them, along the longer side.
    pub fn first_resonance(&self) -> f64 {
        LIGHT / self.permittivity.sqrt() / (2.0 * self.a.max(self.b))
    }

    /// The impedance from one port to another at each frequency, with modes up to `fineness` times as many as usual.
    pub fn impedance(&self, one: &Port, other: &Port, hertz: &[f64], fineness: f64) -> Vec<Complex<f64>> {
        let highest = hertz.iter().copied().fold(0.0, f64::max);
        let fastest = self.wave(highest).norm().max(1.0);
        let narrowest = one.side.min(other.side);
        let count = |side: f64, reach: f64| ((reach * side / PI).ceil() as usize).max(2);
        let moving = [self.a, self.b].map(|side| count(side, fineness * DYNAMIC * fastest));
        let fixed = [self.a, self.b].map(|side| count(side, fineness * STATIC * PI / narrowest));
        let fixed = [fixed[0].max(moving[0]), fixed[1].max(moving[1])];
        self.summed(one, other, hertz, fixed, moving)
    }

    /// The same with modes 0 to `fixed` along each side at rest, and 0 to `moving` at each frequency.
    pub(crate) fn summed(
        &self,
        one: &Port,
        other: &Port,
        hertz: &[f64],
        fixed: [usize; 2],
        moving: [usize; 2],
    ) -> Vec<Complex<f64>> {
        let x = factors(self.a, one.x, other.x, one.side, other.side, fixed[0] + 1);
        let y = factors(self.b, one.y, other.y, one.side, other.side, fixed[1] + 1);
        let resting = self.resting(&x, &y);
        let moving = [moving[0].min(fixed[0]) + 1, moving[1].min(fixed[1]) + 1];
        let scale = MAGNETIC * self.d / (self.a * self.b);
        hertz
            .iter()
            .map(|&f| {
                let k2 = self.wave(f).powi(2);
                let moved = self.moved(&x[..moving[0]], &y[..moving[1]], k2);
                let omega = 2.0 * PI * f;
                Complex::new(0.0, omega * scale) * (-1.0 / k2 + resting + moved)
            })
            .collect()
    }

    /// The wave number in the insulation, with its losses: ω√(με)·√(1 − j(tan δ + skin depth / d)).
    fn wave(&self, hertz: f64) -> Complex<f64> {
        let omega = 2.0 * PI * hertz.max(1.0);
        let skin = (2.0 / (omega * MAGNETIC * self.conductivity)).sqrt();
        let lossy = Complex::new(1.0, -(self.loss_tangent + skin / self.d)).sqrt();
        lossy * omega * (MAGNETIC * ELECTRIC * self.permittivity).sqrt()
    }

    /// Σ over the modes but the first of their weight over k²ₘₙ: what they give at no frequency.
    fn resting(&self, x: &[(f64, f64)], y: &[(f64, f64)]) -> f64 {
        let mut sum = 0.0;
        for &(weight_x, kx2) in x {
            for &(weight_y, ky2) in y {
                let k2 = kx2 + ky2;
                if k2 > 0.0 {
                    sum += weight_x * weight_y / k2;
                }
            }
        }
        sum
    }

    /// What frequency adds to that: Σ weight·k² / (k²ₘₙ (k²ₘₙ − k²)), which falls as 1/k⁴ₘₙ.
    fn moved(&self, x: &[(f64, f64)], y: &[(f64, f64)], k2: Complex<f64>) -> Complex<f64> {
        let mut sum = Complex::new(0.0, 0.0);
        for &(weight_x, kx2) in x {
            for &(weight_y, ky2) in y {
                let mode = kx2 + ky2;
                if mode > 0.0 {
                    sum += k2 * (weight_x * weight_y / mode) / (mode - k2);
                }
            }
        }
        sum
    }
}

/// For each mode along one side: χ² cos(kx₁) cos(kx₂) sinc(kw₁/2) sinc(kw₂/2), and k².
fn factors(side: f64, at: f64, to: f64, wide: f64, other_wide: f64, count: usize) -> Vec<(f64, f64)> {
    (0..count)
        .map(|m| {
            let k = m as f64 * PI / side;
            let chi2 = if m == 0 { 1.0 } else { 2.0 };
            let weight = chi2 * (k * at).cos() * (k * to).cos() * sinc(k * wide / 2.0) * sinc(k * other_wide / 2.0);
            (weight, k * k)
        })
        .collect()
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 { 1.0 } else { x.sin() / x }
}
