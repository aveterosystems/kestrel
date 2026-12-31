//! A line at one frequency: what it loses to its copper and insulation, and what the field inside
//! the copper adds to its impedance.

use std::f64::consts::{PI, TAU};

use super::field::Field;
use super::laminate::{REFERENCE, spread};
use super::rough::rough;
use super::stackup::skin_resistance;
use super::{MAGNETIC, RESISTIVITY};

/// Decibels in a neper.
const DECIBELS: f64 = 8.685_889_638;

/// A sine wave of one frequency on a line. Losses are in decibels per metre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// Size of the impedance, in ohms.
    pub impedance: f64,
    /// Seconds per metre.
    pub delay: f64,
    pub copper_loss: f64,
    pub dielectric_loss: f64,
    pub loss: f64,
}

/// A mode as a lossy line. All in SI units per metre.
#[derive(Clone, Debug)]
pub(super) struct Losses {
    inductance: f64,
    capacitance: f64,
    /// Siemens per metre for each radian per second, of insulation that is the same at every frequency.
    leakage: f64,
    /// Farads per metre for each neper of the spread of laminates that change with frequency.
    dispersion: f64,
    /// Resistance of the tracks to steady current.
    direct: f64,
    /// Times the resistance of a square of skin, for each ten-point roughness Rz of copper, in metres.
    tracks: Vec<(f64, f64)>,
    returns: Vec<(f64, f64)>,
}

impl Losses {
    pub fn new(
        field: &Field,
        direct: &[f64],
        currents: &[f64],
        volts: &[f64],
        inductance: f64,
        capacitance: f64,
    ) -> Self {
        let part = |tracks: bool| {
            let mine = field.crowding.iter().filter(|c| c.track.is_some() == tracks);
            mine.map(|c| (c.roughness, c.shape.between(currents, currents)))
                .collect()
        };
        Self {
            inductance,
            capacitance,
            leakage: field.leakage.between(volts, volts),
            dispersion: field.dispersion.between(volts, volts),
            direct: direct.iter().zip(currents).map(|(r, i)| r * i * i).sum(),
            tracks: part(true),
            returns: part(false),
        }
    }

    /// Ohms per metre. Steady current and thin skin are joined by their cubes, which stays within
    /// 7 % of the filament model in `tests/skin_effect.py` from 1 MHz up, and 1.3 % from 300 MHz.
    pub fn resistance(&self, hertz: f64) -> f64 {
        let (square, depth) = (skin_resistance(hertz), skin_depth(hertz));
        let sum = |parts: &[(f64, f64)]| -> f64 { parts.iter().map(|(rz, k)| square * k * rough(*rz, depth).0).sum() };
        (self.direct.powi(3) + sum(&self.tracks).powi(3)).cbrt() + sum(&self.returns)
    }

    /// Resistance as a share of the line's reactance.
    pub fn drag(&self, hertz: f64) -> f64 {
        self.resistance(hertz) / (TAU * hertz * self.inductance)
    }

    /// Henries per metre, with the field inside the copper. That field stores as much as smooth skin loses. It stops
    /// growing where the skin would be deeper than the copper. Rough copper adds what its loss asks for by Kramers and
    /// Kronig, which stays finite as the frequency falls and so needs no such limit.
    pub fn inductance(&self, hertz: f64) -> f64 {
        let sum = |parts: &[(f64, f64)]| -> f64 { parts.iter().map(|(_, squares)| squares).sum() };
        let tracks = sum(&self.tracks);
        let filled = (self.direct / (tracks * skin_resistance(1.0))).powi(2);
        let smooth = hertz.max(filled);
        let depth = skin_depth(hertz);
        let all = self.tracks.iter().chain(&self.returns);
        let added: f64 = all.map(|(rz, squares)| squares * (rough(*rz, depth).1 - 1.0)).sum();
        let internal =
            skin_resistance(smooth) * (tracks + sum(&self.returns)) / smooth + skin_resistance(hertz) * added / hertz;
        self.inductance + internal / TAU
    }

    /// Farads per metre, and siemens per metre for each radian per second. A laminate that changes with
    /// frequency moves both by its [`spread`], measured from [`REFERENCE`], at which the field was solved.
    fn insulation(&self, hertz: f64) -> (f64, f64) {
        let (real, imaginary) = spread(hertz);
        let moved = real - spread(REFERENCE).0;
        (
            self.capacitance + self.dispersion * moved,
            self.leakage - self.dispersion * imaginary,
        )
    }

    pub fn at(&self, hertz: f64) -> Wave {
        let turn = TAU * hertz;
        let (capacitance, leakage) = self.insulation(hertz);
        let (l, c) = (self.inductance(hertz) * turn, capacitance * turn);
        // The decay and the turn of a wave: the root of (r + jl)(g + jc).
        let travel = |r: f64, g: f64| {
            let real = r * g - l * c;
            let turning = r * c + g * l;
            let phase = ((real.hypot(turning) - real) / 2.0).sqrt();
            // Written so that a small loss is not the difference of two large numbers.
            (DECIBELS * turning / (2.0 * phase), phase)
        };
        let (r, g) = (self.resistance(hertz), leakage * turn);
        let (loss, phase) = travel(r, g);
        Wave {
            impedance: (r.hypot(l) / g.hypot(c)).sqrt(),
            delay: phase / turn,
            copper_loss: travel(r, 0.0).0,
            dielectric_loss: travel(0.0, g).0,
            loss,
        }
    }
}

/// How deep current goes into copper, in metres.
fn skin_depth(hertz: f64) -> f64 {
    (RESISTIVITY / (PI * hertz * MAGNETIC)).sqrt()
}
