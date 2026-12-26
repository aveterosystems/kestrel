//! The equations of a whole board, and where each value lies.

use std::sync::Arc;

use ecad_model::Point;

use super::cables::Lead;
use super::planes::Planes;
use super::sinks::Mounted;
use super::solving::State;
use super::warm_air::WarmAir;
use crate::equations::Csr;
use crate::mesh::{Sheet, Xy, corner_weights};

/// A piece of surface that loses heat.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub value: u32,
    pub m2: f64,
    /// m²K/W between the value and the surface itself.
    pub inner: f64,
    pub way: usize,
}

pub(super) const TOP: usize = 0;

pub(super) const BOTTOM: usize = 1;

pub(super) const EDGE: usize = 2;

pub(super) const CASE: usize = 3;

pub(super) const CABLE: usize = 4;

pub(super) const SINK: usize = 5;

pub(super) struct Heated {
    pub name: String,
    /// What is known of the part itself. Without it, its heat goes into the pads as it is.
    pub inside: Option<Inside>,
    /// (value, share) of the pads' area.
    pub under: Vec<(u32, f64)>,
    pub at: Point,
}

/// The body of a part, halfway between its chip and its pads.
pub(super) struct Inside {
    pub value: usize,
    /// K/W from there to the chip, when the data sheet says so.
    pub to_chip: Option<f64>,
    pub case: Option<Case>,
}

/// What the air sees of a body.
pub(super) struct Case {
    /// Metres: the root of its area, together with its mirror image in the board.
    pub size: f64,
    /// The share of its area that sees the surroundings.
    pub seen: f64,
    /// Whether it hangs under the board.
    pub down: bool,
    /// The board under it, each value with its share.
    pub around: Vec<(u32, f64)>,
}

impl Case {
    /// So many square metres of its top and its sides are in the air.
    pub fn open(&mut self, top: f64, sides: f64) {
        let shed = top + sides;
        self.size = (2.0 * shed).sqrt();
        // Of what a side sees, half is the board.
        self.seen = (top + sides / 2.0) / shed;
    }
}

pub(crate) struct Model {
    pub(super) planes: Planes,
    /// The copper of each layer, and where its values start.
    pub(super) copper: Vec<(Arc<Sheet>, usize)>,
    /// The mesh all laminate planes share, and where the values of the first one start.
    pub(super) board: (Arc<Sheet>, usize),
    pub(super) size: usize,
    /// Where holes and parts start.
    pub(super) extras: usize,
    /// Everything but the cooling.
    pub(super) base: Csr<f64>,
    pub(super) faces: Vec<Face>,
    pub(super) parts: Vec<Heated>,
    /// One for each heatsink of the setup, in the same order.
    pub(super) sinks: Vec<Mounted>,
    /// The ends of cables. Their values come last of all.
    pub(super) leads: Vec<Lead>,
    /// Square metres of one face, and metres along the board, for the cooling.
    pub(crate) face_m2: f64,
    pub(super) length: f64,
    /// The metres of the board's edge that belong to each value of a plane of laminate, and then only what of
    /// them runs across the board as it is drawn.
    pub(super) rim: [Vec<(u32, f64)>; 2],
    pub(super) air: WarmAir,
}

impl Model {
    pub(crate) fn squares(&self) -> usize {
        let copper: usize = self.copper.iter().map(|c| c.0.cells.len()).sum();
        copper + self.board.0.cells.len() * self.planes.all.len()
    }

    /// Every sheet with the place of its values: the copper, then each plane of laminate.
    pub(super) fn sheets(&self) -> impl Iterator<Item = (&Sheet, usize)> {
        let (whole, first) = &self.board;
        let planes = (0..self.planes.all.len()).map(move |p| (&**whole, first + p * whole.free));
        self.copper.iter().map(|(s, first)| (&**s, *first)).chain(planes)
    }

    pub(super) fn part_of<'a>(&self, (sheet, first): (&Sheet, usize), values: &'a [f64]) -> &'a [f64] {
        &values[first..first + sheet.free]
    }

    /// Temperature rise of a copper layer at a place.
    pub(crate) fn rise_at(&self, state: &State, layer: usize, at: Xy) -> f64 {
        let (s, first) = &self.copper[layer];
        let Some(cell) = s.near(at).map(|i| &s.cells[i]) else {
            return 0.0;
        };
        let w = corner_weights(s.square(cell).local(at));
        let one = |n: u32| -> f64 { s.ties(n).iter().map(|&(i, v)| v * state.rise[first + i as usize]).sum() };
        cell.nodes.iter().zip(w).map(|(&n, w)| w * one(n)).sum()
    }
}
