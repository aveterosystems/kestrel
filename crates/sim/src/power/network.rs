//! The mesh of some nets, with the holes and parts that join it.

use std::sync::Arc;

use ecad_model::NetId;
use rayon::prelude::*;

use super::contacts::Contact;
use super::ties::{Tie, resistor};
use crate::equations::{Csr, Entry};
use crate::holes::Hole;
use crate::mesh::{Sheet, Xy, stiffness};
use crate::setup::Setup;
use crate::stack::Stack;

/// One net's copper on one layer, and where its values start in the whole set.
pub(super) struct Sheeted {
    pub net: NetId,
    /// A place in [`Stack::copper`].
    pub layer: usize,
    pub sheet: Arc<Sheet>,
    pub first: usize,
}

/// The two sides of a source, load or measurement.
#[derive(Clone, Debug)]
pub(super) struct Ends {
    /// Places in [`Network::contacts`].
    pub from: Vec<usize>,
    pub to: Vec<usize>,
    /// Where the pins join inside the part. `None` when each pin is held to the same current.
    pub joined: Option<(usize, Option<usize>)>,
}

/// The mesh, and the network of holes and parts on top. It holds as long as only voltages,
/// currents and temperatures change.
pub(crate) struct Network {
    /// Without the numbers that leave the mesh as it is.
    pub(super) setup: Setup,
    pub(super) stack: Stack,
    pub(super) sheets: Vec<Sheeted>,
    pub(super) holes: Vec<Hole>,
    pub(super) contacts: Vec<Contact>,
    pub(super) sources: Vec<Ends>,
    pub(super) loads: Vec<Ends>,
    /// How many values it has.
    pub(super) size: usize,
    pub(super) ties: Vec<Tie>,
    /// The insides of the sources, and the hold on one point of each circuit.
    pub(super) inside: Vec<Entry>,
    /// Values with no path to any source.
    pub(super) dead: Vec<bool>,
}

/// Ties one point of a circuit to zero volts. No current flows in it when the circuit is closed.
pub(super) const HOLD: f64 = 1000.0;

/// Temperature of the copper, in °C.
pub(crate) struct Warmth<'a> {
    /// Used where there is no map.
    pub level: f64,
    pub map: Option<&'a (dyn Fn(usize, Xy) -> f64 + Sync)>,
}

impl Warmth<'_> {
    pub(super) fn at(&self, layer: usize, p: Xy) -> f64 {
        self.map.map_or(self.level, |m| m(layer, p))
    }
}

impl Network {
    pub(crate) fn squares(&self) -> usize {
        self.sheets.iter().map(|s| s.sheet.cells.len()).sum()
    }

    /// Siemens per square of a piece of copper at a temperature.
    pub(super) fn sheet_siemens(&self, layer: usize, celsius: f64) -> f64 {
        self.stack.copper[layer].thickness / self.setup.copper.resistivity_at(celsius)
    }

    /// Ohms of the plating between two layers of a hole.
    pub(super) fn barrel(&self, hole: &Hole, a: usize, b: usize, celsius: f64) -> f64 {
        let length = (self.stack.copper[b].depth - self.stack.copper[a].depth).abs();
        self.setup.copper.resistivity_at(celsius) * length / hole.section(self.setup.copper.plating_um * 1e-6)
    }

    pub(super) fn strength(&self, tie: &Tie, warm: &Warmth) -> f64 {
        if tie.copper {
            self.sheet_siemens(tie.layer, warm.at(tie.layer, tie.at))
        } else {
            1.0
        }
    }

    pub(crate) fn matrix(&self, warm: &Warmth) -> Csr<f64> {
        let blocks: Vec<(usize, Csr<f64>)> = self
            .sheets
            .par_iter()
            .map(|s| {
                let mut e = Vec::with_capacity(s.sheet.cells.len() * 18);
                for c in &s.sheet.cells {
                    let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, s.sheet.middle(c)));
                    let k = stiffness(&c.moments).map(|row| row.map(|v| v * sigma));
                    s.sheet.scatter(&c.nodes, &k, |i, j, v| e.push((i, j, v)));
                }
                (s.first, Csr::from_entries(s.sheet.free, &e))
            })
            .collect();
        let mut loose = self.inside.clone();
        for t in &self.ties {
            let k = self.strength(t, warm);
            loose.extend(t.entries.iter().map(|&(i, j, g)| (i, j, k * g)));
        }
        for h in &self.holes {
            for w in h.nodes.windows(2) {
                let t = warm.at(w[0].0, [h.at.x as f64, h.at.y as f64]);
                resistor(&mut loose, w[0].1, w[1].1, self.barrel(h, w[0].0, w[1].0, t));
            }
        }
        // Copper that nothing feeds would leave the equations without an answer.
        loose.extend(
            self.dead
                .iter()
                .enumerate()
                .filter(|d| *d.1)
                .map(|(i, _)| (i as u32, i as u32, HOLD)),
        );
        Csr::stacked(self.size, &blocks, &loose)
    }
}
