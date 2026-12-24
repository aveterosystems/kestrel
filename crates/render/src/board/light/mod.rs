//! How far light travels along a net's copper from the place that was clicked.
//!
//! Tracks, pads and vias are joined where one ends inside another. Filled areas become a grid of
//! small squares, so light goes round the gaps in a plane and comes out where the next via joins it.
//!
//! - `pieces`: tracks, pads and vias as pieces of copper
//! - `field` and `areas`: the grid of squares, and which hold copper
//! - `travel`: the ways between all of them, and how far each is
//! - `prims`: lit pieces for the graphics card

mod areas;
mod field;
mod pieces;
mod prims;
mod travel;

use std::ops::Range;

use ecad_model::*;

use super::Scene;
use crate::{flat::prims::Prim, mesh::Vertex};
use areas::Areas;
pub(crate) use field::Field;
use pieces::Pieces;
use travel::Ways;

/// A lit net, ready to draw. Make one with [`Scene::light`] away from the drawing thread.
#[derive(Debug, Default)]
pub struct Light {
    pub nets: Vec<NetId>,
    /// The furthest the light goes, in nanometres.
    pub reach: f64,
    pub(crate) prims: Vec<Prim>,
    /// Layer, copper layers and place in `prims`.
    pub(crate) runs: Vec<(usize, u32, Range<u32>)>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    /// Places in the scene's fills.
    pub(crate) fills: Vec<usize>,
    pub(crate) field: Option<Field>,
}

impl Scene {
    /// Lights nets from the place that was clicked, or from any pad when there was none.
    pub fn light(&self, nets: &[NetId], from: Option<Point>) -> Light {
        let lit = |net: NetId| nets.contains(&net) && net != NetId::NONE;
        let fills: Vec<usize> = (0..self.fills.len()).filter(|&i| lit(self.fills[i].net)).collect();
        let pieces = Pieces::new(self, nets);
        let areas = Areas::new(self, &fills);
        let corner = areas
            .as_ref()
            .map(|a| a.field.min + Point::new(a.field.square, a.field.square));
        let start = from.or(pieces.first()).or(corner).unwrap_or_default();
        let reach = Ways::new(self, &pieces, areas.as_ref()).reach(start);
        let mut out = Light {
            nets: nets.to_vec(),
            reach: reach.whole,
            fills,
            ..Default::default()
        };
        out.add_pieces(self, &pieces, &reach);
        let places = pieces.places.len();
        out.field = areas.map(|a| a.finish(|id, at| reach.share(places + id, at)));
        out
    }
}
