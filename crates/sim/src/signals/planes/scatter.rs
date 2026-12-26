//! From the currents of the openings to waves on the lines, and the power that never comes out.

use super::matrix::Matrix;
use super::patterns::Size;
use super::store::Store;
use super::{Number, Planes};

/// The lines that lead to the signal vias and away from them.
#[derive(Clone, Copy, Debug)]
pub struct Lines<'a> {
    /// The wave that comes in at the top of each via: 1 for a single one, 1 and −1 for a pair.
    pub drive: &'a [f64],
    /// Their impedance at the top and at the bottom.
    pub ohms: [f64; 2],
}

/// What comes out of the ends of the vias, for waves of a given size going into the upper ends.
#[derive(Clone, Debug)]
pub struct Scattering {
    /// Volts across each end, in the same order.
    pub volts: Vec<Number>,
    /// The upper ends first, then the lower ones.
    pub waves: Vec<Number>,
    #[cfg(test)]
    into: f64,
}

impl Scattering {
    /// `None` where the figures are beyond what can be worked out.
    pub fn new(planes: &Planes, hertz: Number, lines: &Lines, store: &Store) -> Option<Self> {
        Self::sized(planes, hertz, lines, Size::USED, store)
    }

    pub(super) fn sized(planes: &Planes, hertz: Number, lines: &Lines, size: Size, store: &Store) -> Option<Self> {
        Self::of(planes, &planes.admittance(hertz, size, store)?, lines)
    }

    /// From the currents into the ends of the vias for one volt across each.
    pub(super) fn of(planes: &Planes, currents: &Matrix, lines: &Lines) -> Option<Self> {
        let ends = currents.rows();
        let wave = |i: usize| Number::from(lines.drive.get(i).copied().unwrap_or(0.0));
        let root = |i: usize| lines.ohms[i / planes.signals].sqrt();
        // Waves are volts over the root of Z, so that their squares are power. With y = √Z·Y·√Z what comes
        // out is b = 2(1 + y)⁻¹a − a.
        let one = |i, j| Number::from(f64::from(u8::from(i == j)));
        let equations = Matrix::from_fn(ends, ends, |i, j| one(i, j) + currents[(i, j)] * root(i) * root(j));
        let volts = equations.solve(Matrix::from_fn(ends, 1, |i, _| wave(i) * 2.0))?;
        Some(Self {
            volts: (0..ends).map(|i| volts[(i, 0)] * root(i)).collect(),
            waves: (0..ends).map(|i| volts[(i, 0)] - wave(i)).collect(),
            #[cfg(test)]
            into: lines.drive.iter().map(|d| d * d).sum(),
        })
    }

    /// The share of the power that runs off between the planes, at a steady frequency.
    #[cfg(test)]
    pub fn lost(&self) -> f64 {
        1.0 - self.waves.iter().map(|w| w.norm_sqr()).sum::<f64>() / self.into
    }
}
