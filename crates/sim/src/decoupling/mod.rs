//! Whether a load has enough decoupling capacitors in the right places: the impedance it sees into its supply over
//! frequency, against the most its supply may have.
//!
//! A [`Network`] names the load, its capacitors and its regulator, and [`impedance`] says what the copper makes of them.
//! In reading order:
//!
//! - `sweep`: the branches side by side over frequency, by the lumped network of Smith and others (1999)
//! - `cavity`: a rectangular pair of planes by its modes, and `planes`: finding that pair on a board
//! - `answer`: the inductance of each capacitor's copper from the switching-loop solver, and all of it together
//!
//! docs/SIMULATION.md says how far the answers can be trusted.

mod answer;
mod cavity;
mod planes;
mod sweep;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cavity;
#[cfg(test)]
mod tests_shape;

use ecad_model::NetId;

use crate::loops::Passed;

pub use answer::impedance;
pub use cavity::{COPPER, Cavity, Port};
pub use planes::Planes;
pub use sweep::{Curve, HIGHEST, LOWEST, Series, frequencies, sweep};

/// The most impedance a supply may have for its voltage to stay within a ripple while a load's current steps:
/// Z = V · ripple / ΔI (Smith and others, IEEE Trans. Adv. Packaging 22, 1999). `ripple` is a share, such as 0.02.
pub fn target(volts: f64, ripple: f64, amps: f64) -> f64 {
    volts.abs() * ripple / amps
}

/// One load on a supply, with what feeds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub supply: NetId,
    pub ground: NetId,
    /// The load's pins: it is entered by those on the supply and left by those on ground.
    pub load: Passed,
    pub capacitors: Vec<Capacitor>,
    pub regulator: Regulator,
}

/// A capacitor between the supply and ground, entered by its pad on ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Capacitor {
    pub passed: Passed,
    pub farads: f64,
    /// Its own resistance and inductance, as its maker gives them: ESR and ESL.
    pub ohms: f64,
    pub henries: f64,
}

/// What keeps the supply's voltage: a resistance and an inductance, above which it can't follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Regulator {
    /// Its pads, entered by those on ground. `None` leaves out the copper to it.
    pub passed: Option<Passed>,
    pub ohms: f64,
    pub henries: f64,
}

/// What the load sees.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkResult {
    /// Its shares are the capacitors in the order asked, then the regulator, then the planes if there are any.
    pub curve: Curve,
    /// The inductance of each capacitor's copper from the load, by the switching-loop solver. `None` for one that isn't
    /// joined to the load, which then takes no part.
    pub copper: Vec<Option<f64>>,
    /// The same for the regulator.
    pub regulator_copper: Option<f64>,
    /// The copper's inductance with all of them at once, and as their paths would give side by side. The two differ by
    /// what the paths share.
    pub together: f64,
    pub apart: f64,
    /// What all paths share, in front of them, so that the network gives `together` at high frequency: the load's own
    /// pins and vias, for the most part.
    pub shared: f64,
    /// How far the copper's figures may be off, as a share.
    pub error: f64,
    pub planes: Option<Planes>,
    /// Above this the planes aren't worked out, as they aren't close enough to a rectangle.
    pub trusted_below: Option<f64>,
}
