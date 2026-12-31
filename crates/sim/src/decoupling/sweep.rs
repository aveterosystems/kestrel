//! The branches that feed a load side by side, over frequency: what the load sees, and how much each one carries.
//!
//! This is the lumped network of L. D. Smith, R. E. Anderson, D. W. Forehand, T. J. Pelc and T. Roy, "Power distribution
//! system design methodology and capacitor selection for modern CMOS technology", IEEE Trans. Adv. Packaging 22, 1999:
//! the regulator, each capacitor with its own inductance, and the planes, all at the load behind the inductance of its
//! own way to them.

use std::f64::consts::PI;

use complex_bessel::Complex;

/// The lowest and the highest frequency, and how many to a decade.
pub const LOWEST: f64 = 1e4;
pub const HIGHEST: f64 = 1e9;
const PER_DECADE: usize = 40;

/// A resistance, inductance and capacitance one after the other. A regulator has no capacitance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Series {
    pub ohms: f64,
    pub henries: f64,
    pub farads: Option<f64>,
}

/// What the load sees and what each branch carries, at each frequency.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    pub hertz: Vec<f64>,
    /// The magnitude of the impedance.
    pub ohms: Vec<f64>,
    /// For each branch, in the order given and then the planes: its current over the load's. Near a peak between two
    /// branches, current goes round between them, so these can be more than 1.
    pub shares: Vec<Vec<f64>>,
}

impl Series {
    pub fn at(&self, hertz: f64) -> Complex<f64> {
        let omega = 2.0 * PI * hertz;
        let charge = self.farads.map_or(0.0, |c| -1.0 / (omega * c));
        Complex::new(self.ohms, omega * self.henries + charge)
    }
}

/// From [`LOWEST`] to [`HIGHEST`], evenly on a log scale.
pub fn frequencies() -> Vec<f64> {
    let decades = (HIGHEST / LOWEST).log10().round() as usize;
    let count = decades * PER_DECADE;
    (0..=count)
        .map(|n| LOWEST * 10f64.powf(n as f64 / PER_DECADE as f64))
        .collect()
}

/// All branches side by side behind an inductance they share, with the planes' own impedance at each frequency if
/// there are planes.
pub fn sweep(shared: f64, branches: &[Series], planes: Option<&[Complex<f64>]>, hertz: &[f64]) -> Curve {
    let mut curve = Curve {
        hertz: hertz.to_vec(),
        ohms: vec![],
        shares: vec![vec![]; branches.len() + usize::from(planes.is_some())],
    };
    for (n, &f) in hertz.iter().enumerate() {
        let mut each: Vec<Complex<f64>> = branches.iter().map(|b| b.at(f)).collect();
        each.extend(planes.and_then(|p| p.get(n)));
        let together = 1.0 / each.iter().map(|z| 1.0 / z).sum::<Complex<f64>>();
        curve
            .ohms
            .push((together + Complex::new(0.0, 2.0 * PI * f * shared)).norm());
        for (share, z) in curve.shares.iter_mut().zip(&each) {
            share.push((together / z).norm());
        }
    }
    curve
}
