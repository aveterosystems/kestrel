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
//!   the `contact` between the two and the `fringe` that spreads from its edges. `plated` adds the holes and `parts` the sources of heat.
//!   `shares` divides areas and heat among the values around them. `model` holds the outcome.
//! - `solving` finds the temperatures, with the cooling that `air` works out.
//! - `results` turns them into answers.

mod air;
mod building;
mod contact;
mod fringe;
mod layers;
mod model;
mod outline;
mod parts;
mod planes;
mod plated;
mod results;
mod shape;
mod shares;
mod solving;

use ecad_model::{LayerId, Point};

use crate::map::Map;

pub(crate) use model::Model;
pub(crate) use shape::Shape;
pub(crate) use solving::{State, too_hot};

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
    /// Hottest first, some distance apart.
    pub hottest: Vec<HotPlace>,
    /// Watts put in by parts and by loss in the copper.
    pub from_parts: f64,
    pub from_copper: f64,
    /// Watts that leave by the top, the bottom, the edges and the cases of parts.
    pub out: [f64; 4],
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
    /// °C inside the part, when its thermal figures are known.
    pub junction: Option<f64>,
}

/// One of the hottest places on the copper.
#[derive(Clone, Debug, PartialEq)]
pub struct HotPlace {
    pub at: Point,
    pub layer: LayerId,
    pub celsius: f64,
}
