//! Steady current through the real copper of some nets, their holes, and the parts between them.
//!
//! - `contacts` finds the pads and places that a spot names, and `pin_set` all that a solve needs.
//! - `building` puts a network together from the mesh, the holes and the parts, with the `ties`
//!   between them. `network` holds it and gives its equations.
//! - `circuits` finds what each source feeds. `voltages` gives the first guess and the currents that
//!   drive it, and `solving` solves it.
//! - `results` turns the solved values into answers, with `necks`, `pin_currents` and the `worst` places.

mod building;
mod circuits;
mod contacts;
mod necks;
mod network;
mod pin_currents;
mod pin_set;
mod results;
mod solving;
mod ties;
mod voltages;
mod worst;

use ecad_model::{LayerId, NetId, Point};

use crate::map::Map;
use crate::mesh::Sizes;
use crate::setup::Pins;

pub(crate) use building::{CopperCache, Splits};
pub(crate) use contacts::find_part;
pub(crate) use network::{Network, Warmth};
pub(crate) use pin_currents::PinCurrent;
pub(crate) use pin_set::Job;
pub(crate) use results::{Lost, Solved};
pub(crate) use solving::Ready;

/// Resistance below which a connection counts as perfect: one microvolt at ten amps.
const NOTHING: f64 = 1e-7;

/// Squares are never smaller than this, in nanometres.
const FINEST: f64 = 8000.0;

pub(crate) const SIZES: Sizes = Sizes {
    largest: 2e6,
    smallest: 1e5,
};

/// Where current enters or leaves: some pads, or a bare spot of copper for a measurement.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Pins(Pins),
    /// A round probe pressed on the copper.
    Probe {
        net: String,
        layer: String,
        at: Point,
        diameter: i64,
    },
}

/// Where the current goes, what it loses on the way, and how sure that is.
#[derive(Clone, Debug, Default)]
pub struct Power {
    pub sources: Vec<SourceResult>,
    pub loads: Vec<LoadResult>,
    /// Lost in copper, holes and connections.
    pub loss: f64,
    pub layers: Vec<LayerLoss>,
    pub hole_loss: f64,
    pub holes: Vec<HoleResult>,
    /// Amps across each neck of the setup, in the same order.
    pub necks: Vec<f64>,
    /// Densest first, a few on each net.
    pub worst: Vec<Place>,
    /// Volts and current density over each net and layer.
    pub maps: Vec<Map>,
    /// Estimated error of the voltage drops, as a share of them.
    pub error: f64,
    /// Current in minus current out, as a share of the current. Checked on every solve.
    pub imbalance: f64,
}

/// How one source did.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceResult {
    pub name: String,
    pub amps: f64,
    /// Volts at its own pins, under load.
    pub volts: f64,
}

/// How one load did.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadResult {
    pub name: String,
    pub amps: f64,
    /// Volts that reach it, between its supply and ground pins.
    pub volts: f64,
    /// Volts at its worst pair of pins.
    pub worst_volts: f64,
    pub at: Point,
}

/// Current through one plated hole.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleResult {
    pub at: Point,
    pub net: NetId,
    /// False for a part's own pin.
    pub via: bool,
    /// The most that flows between any two of its layers.
    pub amps: f64,
    /// Amps per square millimetre of plating.
    pub density: f64,
    pub drill_mm: f64,
}

/// What one net loses on one layer.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerLoss {
    pub net: NetId,
    pub layer: LayerId,
    pub watts: f64,
}

/// One of the worst places, with the reason in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub at: Point,
    /// `None` for a hole.
    pub layer: Option<LayerId>,
    pub net: NetId,
    /// Amps per square millimetre.
    pub density: f64,
    pub cause: String,
}
