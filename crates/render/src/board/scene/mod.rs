//! A board as lists the graphics card can draw, and what is needed to find things in it.
//!
//! - `build`: makes a scene from a board
//! - `collect`: turns each thing on the board into solids and outlines
//! - `copper` and `words`: the same for pads, vias and zones, and for texts
//! - `unplaced`: how parts that are not placed look
//! - `edge`: the board's outline as closed rings
//! - `pack`: sorts it all by layer and place into the lists
//! - `owners`: which item each piece in the lists is of
//! - `chunks`: runs of things close together, so a frame can skip what is out of view

mod build;
mod chunks;
mod collect;
mod copper;
pub(crate) mod edge;
mod owners;
mod pack;
mod unplaced;
mod words;

use std::ops::Range;

use ecad_model::*;

use super::{Item, index::Index, labels::Labels};
use crate::{
    flat::prims::{Ink, Prim},
    mesh::Vertex,
    serial::Serial,
};
pub(crate) use chunks::Chunk;
pub(crate) use copper::is_small;
pub(crate) use owners::{Hidden, Owner, Owners, without};

/// Corners that stray less than this are dropped, in nanometres, for each level of detail.
const DETAIL: [f64; 3] = [0.0, 4_000.0, 16_000.0];
pub(crate) const LEVELS: usize = DETAIL.len();
/// A level is used once a pixel covers this many times its error, so a change of level cannot be seen.
const HIDDEN: f64 = 3.0;

/// A board, ready to draw and to pick from. Making one is slow work, so it belongs on a background thread.
pub struct Scene {
    pub(crate) serial: Serial,
    pub board: Board,
    /// Everything drawn.
    pub bounds: Rect,
    /// The board's own outline, or everything when it has none.
    pub outline: Rect,
    pub(crate) origin: Point,
    pub(crate) prims: Vec<Prim>,
    pub(crate) chunks: Vec<Chunk>,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) mesh_chunks: Vec<Chunk>,
    pub(crate) parts: Vec<Part>,
    pub(crate) fills: Vec<Fill>,
    /// Marks on vias that do not go all the way through, then holes.
    pub(crate) marks: Vec<Ink>,
    /// How many of those are not holes.
    pub(crate) spans: u32,
    pub(crate) mark_chunks: Vec<Chunk>,
    /// Which item each prim, triangle and mark is of.
    pub(crate) owners: Owners,
    pub(crate) labels: Labels,
    pub(crate) index: Index,
    /// Copper items of each net.
    pub(crate) copper: Vec<Vec<Item>>,
}

/// Where each part of a layer is in the lists.
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    /// Chunks of prims drawn at every level of detail.
    pub plain: Range<usize>,
    /// Chunks of prims for each level: long drawings and the edges of filled shapes.
    pub fine: [Range<usize>; LEVELS],
    /// Chunks of triangles for each level.
    pub mesh: [Range<usize>; LEVELS],
    /// Edges and triangles of filled areas, which are often not shown at all.
    pub areas: [(Range<usize>, Range<usize>); LEVELS],
}

/// The copper of one filled area, so a lit net can be drawn on its own.
#[derive(Clone, Debug)]
pub(crate) struct Fill {
    pub net: NetId,
    pub layer: LayerId,
    /// A place in the board's zones, and in that zone's fills.
    pub zone: (u32, u32),
    pub mesh: [Range<u32>; LEVELS],
    pub edges: [Range<u32>; LEVELS],
}

impl Scene {
    /// Which level of detail suits a scale in pixels per nanometre.
    pub(crate) fn level(scale: f64) -> usize {
        DETAIL.iter().rposition(|d| d * HIDDEN * scale <= 1.0).unwrap_or(0)
    }

    /// Bytes this scene takes on the graphics card.
    pub fn gpu_bytes(&self) -> usize {
        size_of_val(&*self.prims)
            + size_of_val(&*self.vertices)
            + size_of_val(&*self.indices)
            + size_of_val(&*self.marks)
    }

    /// How many shapes and triangles it holds, at full detail.
    pub fn counts(&self) -> (usize, usize) {
        let of = |chunks: &[Chunk], r: &Range<usize>| chunks[r.clone()].iter().map(|c| c.run.len()).sum::<usize>();
        let shapes = self
            .parts
            .iter()
            .map(|p| of(&self.chunks, &p.plain) + of(&self.chunks, &p.fine[0]) + of(&self.chunks, &p.areas[0].0))
            .sum();
        (
            shapes,
            self.parts
                .iter()
                .map(|p| of(&self.mesh_chunks, &p.mesh[0]) + of(&self.mesh_chunks, &p.areas[0].1))
                .sum::<usize>()
                / 3,
        )
    }
}
