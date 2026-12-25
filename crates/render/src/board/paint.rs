//! Results painted over the copper, such as voltage or temperature.

use std::ops::Range;

use ecad_model::*;
use rayon::prelude::*;

use super::{Light, Scene, layers::is_copper};
use crate::{
    colour::{Colour, rgb},
    flat::prims::Tile,
};

/// The colours from the lowest value to the highest.
pub const RAMP: [Colour; 5] = [
    rgb(0x1b3a6e),
    rgb(0x5448a8),
    rgb(0xb24692),
    rgb(0xec684e),
    rgb(0xfcd46e),
];

/// A square with a value at each corner, from 0 at the start of the ramp to 1 at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    /// Top left corner in nanometres.
    pub min: [f64; 2],
    pub side: f64,
    /// Top left, top right, bottom left, bottom right.
    pub values: [f32; 4],
}

/// What the squares of a layer show through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    /// The copper of the painted nets, on every layer that shows.
    Nets,
    /// The whole board, on the active layer alone.
    Board,
    /// All copper of the layer, on the active layer alone.
    Copper,
}

/// A painted layer: what shows through what, and its squares.
pub(crate) type Painted = (LayerId, Through, Range<u32>);

/// Squares over one or more layers, ready to draw. Make one with [`Scene::paint`] away from the drawing thread.
#[derive(Debug)]
pub struct Painting {
    pub(crate) net: Light,
    pub(crate) tiles: Vec<Tile>,
    /// In the order they are drawn on the same layer.
    pub(crate) layers: Vec<Painted>,
    /// From one contour line to the next, as a share of the ramp. Zero for none.
    pub(crate) contour: f32,
    pub(crate) ramp: [Colour; 5],
}

impl Painting {
    /// The same squares in other colours than [`RAMP`].
    pub fn in_colours(self, ramp: [Colour; 5]) -> Self {
        Self { ramp, ..self }
    }

    /// Whether the board shows through some of its colours. It is dimmed, so that they stand out from it.
    pub(crate) fn is_glass(&self) -> bool {
        self.ramp.iter().any(|colour| colour[3] < 1.0)
    }

    /// Whether it covers the whole board, so that there is nothing left to dim.
    pub(crate) fn covers(&self) -> bool {
        !self.is_glass() && self.layers.iter().any(|l| l.1 == Through::Board)
    }
}

impl Scene {
    /// Makes squares ready to draw over some layers. `nets` are those whose copper they show through.
    pub fn paint(&self, nets: &[NetId], layers: Vec<(LayerId, Through, Vec<Square>)>, contour: f32) -> Painting {
        let tile = |s: &Square| {
            // Both ends are rounded by themselves, so neighbours of any size meet without a gap.
            let end = |v: f64, k: usize| {
                let from = [self.origin.x, self.origin.y][k] as f64;
                (v - from).round() as i32
            };
            let min = [end(s.min[0], 0), end(s.min[1], 1)];
            Tile {
                min,
                side: end(s.min[0] + s.side, 0) - min[0],
                values: s.values.map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16),
            }
        };
        let mut tiles = vec![];
        let mut runs = vec![];
        for (layer, through, squares) in layers.into_iter().filter(|l| is_copper(&self.board, l.0)) {
            let first = tiles.len() as u32;
            tiles.par_extend(squares.par_iter().map(tile));
            runs.push((layer, through, first..tiles.len() as u32));
        }
        Painting {
            net: self.light(nets, None),
            tiles,
            layers: runs,
            contour,
            ramp: RAMP,
        }
    }

    /// Makes squares ready to draw over the whole board, whichever layer is the active one.
    pub fn paint_over(&self, squares: Vec<Square>, ramp: [Colour; 5]) -> Painting {
        let first = self.board.copper().next().map(|l| (l, Through::Board, squares));
        let mut painting = self.paint(&[], first.into_iter().collect(), 0.0);
        let every = 0..painting.tiles.len() as u32;
        painting.layers = self
            .board
            .copper()
            .map(|l| (l, Through::Board, every.clone()))
            .collect();
        painting.in_colours(ramp)
    }
}
