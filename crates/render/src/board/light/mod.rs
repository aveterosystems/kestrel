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

use std::{collections::HashSet, ops::Range};

use ecad_model::*;

use super::{Item, Scene, scene::Fill, scene::Owner};
use crate::{flat::prims::Prim, mesh::Vertex, serial::Serial};
use areas::Areas;
pub(crate) use field::Field;
use pieces::Pieces;
use travel::Ways;

/// Lit nets, parts or things, ready to draw. Make one with [`Scene::light`], [`Scene::light_parts`] or
/// [`Scene::light_items`] away from the drawing thread.
#[derive(Debug, Default)]
pub struct Light {
    pub nets: Vec<NetId>,
    /// The lit parts. The names of all others step back.
    pub(crate) parts: HashSet<Owner>,
    /// The furthest the light goes, in nanometres.
    pub reach: f64,
    pub(crate) prims: Vec<Prim>,
    /// Layer, copper layers and place in `prims`.
    pub(crate) runs: Vec<(usize, u32, Range<u32>)>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    /// The same for pads of odd shapes, with their place in `indices`.
    pub(crate) odd: Vec<(usize, u32, Range<u32>)>,
    /// The scene it was made for, and places in the fills of that one.
    fills: (Serial, Vec<usize>),
    pub(crate) field: Option<Field>,
}

impl Scene {
    /// Lights nets from the place that was clicked, or from any pad when there was none.
    pub fn light(&self, nets: &[NetId], from: Option<Point>) -> Light {
        let lit = |net: NetId| nets.contains(&net) && net != NetId::NONE;
        let fills: Vec<usize> = (0..self.fills.len()).filter(|&i| lit(self.fills[i].net)).collect();
        let copper = nets.iter().filter(|net| **net != NetId::NONE);
        let copper = copper.filter_map(|net| self.copper.get(net.0 as usize)).flatten();
        let pieces = Pieces::new(self, copper.copied());
        let areas = Areas::new(self, &fills);
        let corner = areas
            .as_ref()
            .map(|a| a.field.min + Point::new(a.field.square, a.field.square));
        let start = from.or(pieces.first()).or(corner).unwrap_or_default();
        let reach = Ways::new(self, &pieces, areas.as_ref()).reach(start);
        let mut out = Light {
            nets: nets.to_vec(),
            reach: reach.whole,
            fills: (self.serial, fills),
            ..Default::default()
        };
        out.add_pieces(self, &pieces, |place, at| reach.share(place, at));
        let places = pieces.places.len();
        out.field = areas.map(|a| a.finish(|id, at| reach.share(places + id, at)));
        out
    }

    /// Lights the pads of some footprints, all at once, as light does not travel from part to part.
    pub fn light_parts(&self, parts: &[u32]) -> Light {
        let pads = |&part: &u32| {
            let count = self.board.footprints.get(part as usize).map_or(0, |f| f.pads.len());
            (0..count as u32).map(move |pad| Item::Pad(part, pad))
        };
        let mut out = Light {
            parts: parts.iter().map(|&part| Owner::of(Item::Footprint(part))).collect(),
            ..Default::default()
        };
        out.add_pieces(self, &Pieces::new(self, parts.iter().flat_map(pads)), |_, _| 0.0);
        out
    }

    /// Lights some of the tracks, vias, pads and areas all at once, whatever nets they are on. Nothing else has copper to
    /// light.
    pub fn light_items(&self, items: &[Item]) -> Light {
        let board = &self.board;
        let has_copper = |item: &Item| match *item {
            Item::Track(n) => (n as usize) < board.tracks.len(),
            Item::Via(n) => (n as usize) < board.vias.len(),
            Item::Pad(part, pad) => {
                let part = board.footprints.get(part as usize);
                part.is_some_and(|part| (pad as usize) < part.pads.len())
            }
            _ => false,
        };
        let is_area = |item: &Item| match *item {
            Item::Zone(n) => Some(n),
            _ => None,
        };
        let areas: HashSet<u32> = items.iter().filter_map(is_area).collect();
        let fills: Vec<usize> = (0..self.fills.len())
            .filter(|&fill| areas.contains(&self.fills[fill].zone.0))
            .collect();
        let field = Areas::new(self, &fills).map(|areas| areas.finish(|_, _| 0.0));
        let mut out = Light {
            fills: (self.serial, fills),
            field,
            ..Default::default()
        };
        let pieces = Pieces::new(self, items.iter().copied().filter(has_copper));
        out.add_pieces(self, &pieces, |_, _| 0.0);
        out
    }
}

impl Light {
    /// The lit fills of a scene. A light that fades away may lie over the next scene, where its places mean nothing.
    pub(crate) fn fills<'a>(&'a self, scene: &'a Scene) -> impl Iterator<Item = &'a Fill> {
        let places = if self.fills.0 == scene.serial {
            &self.fills.1[..]
        } else {
            &[]
        };
        places.iter().map(|&f| &scene.fills[f])
    }
}
