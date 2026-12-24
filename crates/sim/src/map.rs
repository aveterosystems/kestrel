//! Results painted over the copper, for the canvas.

use std::sync::Arc;

use ecad_model::{LayerId, NetId, Point};

use crate::tree::{Sheet, corner_weights};

/// A value over one layer: volts for a net, or °C for the whole board.
#[derive(Clone, Debug)]
pub struct Map {
    pub layer: LayerId,
    /// `None` for temperature.
    pub net: Option<NetId>,
    sheet: Arc<Sheet>,
    pub(crate) nodes: Vec<f64>,
    pub(crate) density: Vec<f32>,
}

/// One square of a [`Map`]. The copper inside it may cover only a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapSquare {
    /// Top left corner in nanometres.
    pub min: [f64; 2],
    pub side: f64,
    /// Top left, top right, bottom left, bottom right.
    pub values: [f64; 4],
    /// Amps per square millimetre. Zero for temperature.
    pub density: f64,
    /// The share of the square that is copper, or board for temperature.
    pub covered: f64,
}

impl Map {
    pub(crate) fn new(
        layer: LayerId,
        net: Option<NetId>,
        sheet: Arc<Sheet>,
        nodes: Vec<f64>,
        density: Vec<f32>,
    ) -> Self {
        Self {
            layer,
            net,
            sheet,
            nodes,
            density,
        }
    }

    fn square(&self, i: usize) -> MapSquare {
        let c = &self.sheet.cells[i];
        let s = self.sheet.square(c);
        MapSquare {
            min: s.min,
            side: s.side,
            values: c.nodes.map(|n| self.nodes[n as usize]),
            density: self.density.get(i).map_or(0.0, |&d| d as f64),
            covered: c.moments[0],
        }
    }

    pub fn squares(&self) -> impl ExactSizeIterator<Item = MapSquare> + '_ {
        (0..self.sheet.cells.len()).map(|i| self.square(i))
    }

    /// The current density at the corners of each square, evened out between the squares that meet there. For drawing:
    /// each square by itself knows only one figure.
    pub fn densities(&self) -> Vec<[f32; 4]> {
        let mut sums = vec![[0.0f64; 2]; self.nodes.len()];
        for (c, &d) in self.sheet.cells.iter().zip(&self.density) {
            let area = c.moments[0] * self.sheet.square(c).side.powi(2);
            for n in c.nodes {
                let s = &mut sums[n as usize];
                *s = [s[0] + area * f64::from(d), s[1] + area];
            }
        }
        let at = |n: u32| (sums[n as usize][0] / sums[n as usize][1].max(f64::MIN_POSITIVE)) as f32;
        self.sheet.cells.iter().map(|c| c.nodes.map(at)).collect()
    }

    /// The value and current density at a place, or `None` where there is no copper.
    pub fn at(&self, p: Point) -> Option<(f64, f64)> {
        let p = [p.x as f64, p.y as f64];
        let s = self.square(self.sheet.find(p)?);
        let w = corner_weights([(p[0] - s.min[0]) / s.side, (p[1] - s.min[1]) / s.side]);
        Some(((0..4).map(|k| w[k] * s.values[k]).sum(), s.density))
    }
}
