//! Steady temperature of the whole board.
//!
//! Every copper layer has a mesh of its own, on which copper that does not touch stays apart, so
//! heat never crosses a gap for free. Between the layers lie planes of laminate. Copper hands heat
//! to the laminate above and below it, plated holes join the layers, and heat leaves by both faces
//! and the edges.
//!
//! - `shape` holds what does not depend on the mesh, with the board's `outline`. `planes` cuts the
//!   laminate into slabs.
//! - `building` puts the equations together. `layers` joins each copper layer to what it lies on, by
//!   the `contact` between the two and the `fringe` that spreads from its edges. `plated` adds the holes, `parts` the sources of heat and
//!   `cables` what leaves the board by `wire`.
//!   `shares` divides areas and heat among the values around them. `model` holds the outcome.
//!   `sinks` puts heatsinks on them, which cool by their `fins`.
//! - `solving` finds the temperatures, with the cooling that `air` works out for the hot `patch` of each face
//!   the `warm_air` that lies over the rest of it, and the `wind` that blows along it from a known side,
//!   stirred by the `bumps` in its way.
//! - `results` turns them into answers, with the `doubt` that comes from what is not known about the board and what
//!   `readings` of the real one tell of each `place` on it.

mod air;
mod body;
mod body_air;
mod building;
mod bumps;
mod cables;
mod contact;
mod doubt;
mod fins;
mod fringe;
mod layers;
mod model;
mod network;
mod package;
mod parts;
mod patch;
mod place;
mod planes;
mod plated;
mod readings;
mod results;
mod shape;
mod shares;
mod sinks;
mod solving;
mod warm_air;
mod wind;
mod wire;

use ecad_model::{LayerId, Point};

use crate::map::Map;
use crate::setup::Expected;

pub(crate) use model::Model;
pub(crate) use shape::Shape;
pub(crate) use solving::{GOAL, ROUGH, State, too_hot};

/// W/mK. Foil and plating are slightly below pure copper's 401.
const COPPER: f64 = 390.0;
/// Squares are never smaller than this, in nanometres: of copper, and of laminate, where the
/// distance between planes blurs anything smaller.
const FINEST: [f64; 2] = [8e3, 1e5];

/// How warm the board and its parts get, and where the heat goes.
#[derive(Clone, Debug, Default)]
pub struct Heat {
    /// °C on each copper layer: first the board itself, then the copper, to be drawn in that order.
    pub maps: Vec<Map>,
    pub parts: Vec<PartResult>,
    /// One for each cable of the setup, in the same order.
    pub cables: Vec<CableResult>,
    /// One for each heatsink of the setup, in the same order.
    pub sinks: Vec<SinkResult>,
    /// One for each reading of the setup, in the same order. The temperatures above take in those that are used. Those of
    /// cables, and the watts, stay as they were worked out.
    pub readings: Vec<ReadingResult>,
    /// Hottest first, some distance apart.
    pub hottest: Vec<HotPlace>,
    /// Watts put in by parts and by loss in the copper.
    pub from_parts: f64,
    pub from_copper: f64,
    /// Watts that leave by the top, the bottom, the edges, the cases of parts, the cables and the heatsinks. Cables that
    /// carry much current may bring some instead, which is then below zero.
    pub out: [f64; 6],
    /// Estimated error of the temperature rise, as a share of it: an average over the board, from the
    /// squares. The slices of laminate add up to about 2 % near small hot pads.
    pub error: f64,
    /// Heat in minus heat out, as a share. Checked on every solve.
    pub imbalance: f64,
}

impl Heat {
    /// °C at a place on a copper layer, or `None` off the board.
    pub fn at(&self, layer: LayerId, p: Point) -> Option<f64> {
        let mut maps = self.maps.iter().rev().filter(|m| m.layer == layer);
        maps.find_map(|m| m.at(p)).map(|v| v.0)
    }
}

/// The temperature of one part.
#[derive(Clone, Debug, PartialEq)]
pub struct PartResult {
    pub part: String,
    pub at: Point,
    /// °C of the board under its pads, on average.
    pub board: f64,
    /// °C of the hottest spot under its pads.
    pub hottest: f64,
    /// °C of the part's top when its body is known: at its middle if the setup has a figure to there, or else on average.
    pub top: Option<f64>,
    /// °C inside the part, when its thermal figures are known.
    pub junction: Option<f64>,
    /// Kelvin by which the hottest spot may well be off either way, as in [`HotPlace::within`].
    pub within: f64,
    /// The share of their rise by which the top and the chip may well be off.
    pub body_within: f64,
}

/// What became of a temperature that was measured.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadingResult {
    /// What it is held against. `None` when nothing is worked out for that place.
    pub expected: Option<Expected>,
    /// Whether it counts. One that is further off than all that is not known explains does not.
    pub used: bool,
}

/// What the wires of one cable do.
#[derive(Clone, Debug, PartialEq)]
pub struct CableResult {
    pub part: String,
    /// Watts they take off the board together, or below zero what they bring.
    pub watts: f64,
    /// The most that any one of them carries.
    pub amps: f64,
    /// °C where the warmest of them leaves its pad.
    pub end: f64,
    /// °C of the warmest far from the board, where only its own current warms it.
    pub far: f64,
}

/// What a heatsink does.
#[derive(Clone, Debug, PartialEq)]
pub struct SinkResult {
    pub part: String,
    pub found: Result<SinkHeat, NoSink>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SinkHeat {
    /// °C where the part heats it, its hottest point.
    pub celsius: f64,
    /// The share of its rise by which that may well be off.
    pub within: f64,
    /// Watts it gives to the air.
    pub watts: f64,
}

/// Why a heatsink does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSink {
    /// Not everything about it is given.
    Unfinished,
    /// The part is not given any heat, or nothing is known of its body.
    NoBody,
}

/// One of the hottest places on the copper.
#[derive(Clone, Debug, PartialEq)]
pub struct HotPlace {
    pub at: Point,
    pub layer: LayerId,
    pub celsius: f64,
    /// Kelvin by which it may well be off either way: from the copper as it was made, the laminate, the plating,
    /// the air's cooling and the mesh.
    pub within: f64,
    /// What that comes from before any reading, as in [`Expected::shares`].
    pub shares: [f64; 6],
}
