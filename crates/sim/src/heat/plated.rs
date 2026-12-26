//! Heat through plated holes, from layer to layer and into the laminate they go through.

use std::collections::HashMap;
use std::f64::consts::PI;

use rayon::prelude::*;

use super::COPPER;
use super::building::{Builder, tied};
use crate::equations::Entry;
use crate::holes::{Hole, ring_ties};
use crate::mesh::Sheet;

/// W/mK of tin and silver solder.
pub(super) const SOLDER: f64 = 58.0;

/// The ties of a hole to the copper of each layer it meets, and to one plane of laminate. Its own
/// value is still `u32::MAX`.
struct Met {
    copper: Vec<(usize, Vec<Entry>)>,
    wall: Vec<Entry>,
}

/// How many holes share each square of a sheet.
type Crowds = HashMap<usize, f64>;

impl Builder<'_> {
    /// Adds the plated holes, with a value of their own on every layer whose copper they meet.
    pub(super) fn add_holes(&mut self) {
        for (hole, met) in self.shape.holes.iter().zip(self.met()) {
            if met.copper.len() > 1 {
                self.add_hole(hole, met);
            }
        }
    }

    /// What each hole meets.
    fn met(&self) -> Vec<Met> {
        let holes = &self.shape.holes;
        let on_layers: Vec<Crowds> = self
            .copper
            .iter()
            .enumerate()
            .map(|(l, (s, _))| crowds(s, holes.iter().filter(|h| h.layers.contains(&l))))
            .collect();
        let in_laminate = crowds(&self.laminate, holes);
        holes
            .par_iter()
            .map(|h| {
                let on = |l: usize| {
                    let (s, first) = &self.copper[l];
                    Some((l, ring(h, s, *first, &on_layers[l])?))
                };
                let copper: Vec<_> = h.layers.clone().filter_map(on).collect();
                let wall = (copper.len() > 1).then(|| ring(h, &self.laminate, self.first, &in_laminate));
                Met {
                    copper,
                    wall: wall.flatten().unwrap_or_default(),
                }
            })
            .collect()
    }

    fn add_hole(&mut self, hole: &Hole, met: Met) {
        let radius = hole.drill * 1e-9 / 2.0;
        let fill = if hole.via { 0.0 } else { SOLDER * PI * radius * radius };
        let conduct = COPPER * hole.section(self.setup.copper.plating_um * 1e-6) + fill;
        let mut above: Option<usize> = None;
        for (layer, ring) in met.copper {
            let node = self.size as u32;
            self.size += 1;
            let real = |i: u32| if i == u32::MAX { node } else { i };
            let sheet = COPPER * self.shape.stack.copper[layer].thickness;
            self.loose
                .extend(ring.into_iter().map(|(i, j, g)| (real(i), real(j), g * sheet)));
            let Some(above) = above.replace(layer) else { continue };
            let depths = [above, layer].map(|l| self.shape.stack.copper[l].depth);
            self.entries
                .extend(tied(node - 1, node, conduct / (depths[1] - depths[0])));
            self.warm_laminate(&met.wall, node, depths);
        }
    }

    /// The wall also warms the laminate it goes through. Its temperature there lies between those at
    /// the two layers, whose values are `node - 1` and `node`.
    fn warm_laminate(&mut self, wall: &[Entry], node: u32, [top, bottom]: [f64; 2]) {
        for (p, plane) in self.planes.all.iter().enumerate() {
            let low = (plane.depth - top) / (bottom - top);
            if !(0.0..1.0).contains(&low) {
                continue;
            }
            let down = (p * self.laminate.free) as u32;
            let real = |i: u32| match i {
                u32::MAX => [(node - 1, 1.0 - low), (node, low)],
                i => [(i + down, 1.0), (i + down, 0.0)],
            };
            for &(i, j, g) in wall {
                let g = g * self.setup.laminate.along * 2.0 * plane.half;
                for (i, v) in real(i) {
                    let pairs = real(j).map(|(j, w)| (i, j, g * v * w));
                    self.loose.extend(pairs.into_iter().filter(|e| e.2 != 0.0));
                }
            }
        }
    }
}

fn crowds<'a>(sheet: &Sheet, holes: impl IntoIterator<Item = &'a Hole>) -> Crowds {
    let mut crowds = Crowds::new();
    for cell in holes.into_iter().filter_map(|h| sheet.beneath(h.middle())) {
        *crowds.entry(cell).or_default() += 1.0;
    }
    crowds
}

fn ring(hole: &Hole, sheet: &Sheet, first: usize, crowds: &Crowds) -> Option<Vec<Entry>> {
    let own = sheet.beneath(hole.middle()).and_then(|c| crowds.get(&c));
    ring_ties(sheet, first, hole, own.copied().unwrap_or(1.0))
}
