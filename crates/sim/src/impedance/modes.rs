//! From matrices to what a designer asks for: impedance, delay, coupling and loss.

use super::dense::{Square, cholesky, inverse_root};
use super::field::Field;
use super::loss::{Losses, Wave};
use super::{ELECTRIC, LIGHT, MAGNETIC};

/// A way to drive the tracks. The figures are for fast edges, whose current keeps to the skin, and at 1 GHz where a
/// laminate changes with frequency.
#[derive(Clone, Debug)]
pub struct Mode {
    /// Ohms.
    pub impedance: f64,
    /// Effective dielectric constant.
    pub permittivity: f64,
    /// Seconds per metre.
    pub delay: f64,
    pub(super) losses: Losses,
}

impl Mode {
    /// The line at one frequency, with the loss of its materials, the field inside the copper, and the dielectric
    /// constant of laminates at that frequency.
    pub fn at(&self, hertz: f64) -> Wave {
        self.losses.at(hertz)
    }
}

/// Two tracks driven together.
#[derive(Clone, Debug)]
pub struct Pair {
    /// Against each other. The impedance is between the two tracks.
    pub differential: Mode,
    /// Alike. The impedance is from both tracks to the return.
    pub common: Mode,
}

impl Pair {
    /// Of one track while the pair is driven against each other.
    pub fn odd(&self) -> f64 {
        self.differential.impedance / 2.0
    }

    /// Of one track while the pair is driven alike.
    pub fn even(&self) -> f64 {
        self.common.impedance * 2.0
    }
}

/// How much of a step on one track shows up on a quiet one, when every end is matched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crosstalk {
    /// Share of the step at the near end, once the line is longer than half the step's rise.
    pub near: f64,
    /// At the far end, in seconds per metre: times the length, over the rise time, is the share.
    /// It is negative when the pulse goes the other way.
    pub far: f64,
}

/// The matrices of a line, in SI units per metre.
pub(super) struct Matrices {
    pub capacitance: Square,
    pub inductance: Square,
    pub impedance: Square,
}

impl Matrices {
    pub fn new(field: &Field) -> Option<Self> {
        let inductance = field.in_air.clone().inverse()?.scaled(ELECTRIC * MAGNETIC).symmetric();
        let root = cholesky(&inductance)?;
        let middle = root.transposed().times(&field.capacitance).times(&root).symmetric();
        let impedance = root
            .times(&inverse_root(&middle)?)
            .times(&root.transposed())
            .symmetric();
        Some(Self {
            capacitance: field.capacitance.clone(),
            inductance,
            impedance,
        })
    }

    /// Differential for two tracks, and the first track's own otherwise.
    pub fn main_impedance(&self) -> f64 {
        match self.impedance.size {
            2 => self.impedance.between(&[1.0, -1.0], &[1.0, -1.0]),
            _ => self.impedance.at(0, 0),
        }
    }

    /// The mode that carries these currents.
    fn mode(&self, currents: &[f64], field: &Field, direct: &[f64]) -> Mode {
        let impedance = self.impedance.between(currents, currents);
        let inductance = self.inductance.between(currents, currents);
        let delay = inductance / impedance;
        let voltages: Vec<f64> = self.impedance.apply(currents).iter().map(|v| v / impedance).collect();
        Mode {
            impedance,
            permittivity: (delay * LIGHT).powi(2),
            delay,
            losses: Losses::new(field, direct, currents, &voltages, inductance, delay / impedance),
        }
    }

    /// Each track by itself, while the others carry no current.
    pub fn singles(&self, field: &Field, direct: &[f64]) -> Vec<Mode> {
        (0..direct.len()).map(|i| self.alone(i, field, direct)).collect()
    }

    /// One track by itself.
    pub fn alone(&self, track: usize, field: &Field, direct: &[f64]) -> Mode {
        let currents: Vec<f64> = (0..direct.len()).map(|j| f64::from(u8::from(track == j))).collect();
        self.mode(&currents, field, direct)
    }

    /// `None` unless there are two tracks.
    pub fn pair(&self, field: &Field, direct: &[f64]) -> Option<Pair> {
        if direct.len() != 2 {
            return None;
        }
        let alike = self.impedance.clone().inverse()?.apply(&[1.0, 1.0]);
        let whole = alike[0] + alike[1];
        Some(Pair {
            differential: self.mode(&[1.0, -1.0], field, direct),
            common: self.mode(&[alike[0] / whole, alike[1] / whole], field, direct),
        })
    }

    pub fn crosstalk(&self, quiet: usize, loud: usize) -> Crosstalk {
        let share = |m: &Square| m.at(quiet, loud) / (m.at(quiet, quiet) * m.at(loud, loud)).sqrt();
        let (magnetic, electric) = (share(&self.inductance), -share(&self.capacitance));
        let delay = |i: usize| (self.inductance.at(i, i) * self.capacitance.at(i, i)).sqrt();
        Crosstalk {
            near: (magnetic + electric) / 4.0,
            far: (electric - magnetic) / 2.0 * (delay(quiet) * delay(loud)).sqrt(),
        }
    }
}
