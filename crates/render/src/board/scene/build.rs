//! Makes a scene from a board.

use ecad_model::*;

use super::{Scene, collect::collect, edge::edge_rings, pack::pack};
use crate::{
    board::{Item, index::Index, labels::Labels},
    flat::palette::Palette,
    serial::Serial,
};

impl Scene {
    /// Turns a board into lists the graphics card can draw.
    pub fn build(board: &Board) -> Self {
        Self::with_edge(board, edge_rings(board))
    }

    /// The same for some of the things on a board, which have no board under them.
    pub(crate) fn of_some(some: &Board) -> Self {
        Self::with_edge(some, vec![])
    }

    /// `rings` are those of the board's edge.
    fn with_edge(board: &Board, rings: Polygon) -> Self {
        let index = Index::build(board);
        let outline = Rect::around(rings.iter().flatten().copied());
        let bounds = index.bounds().union(outline);
        let origin = if bounds.is_empty() {
            Point::ZERO
        } else {
            Point::new(bounds.min.x.midpoint(bounds.max.x), bounds.min.y.midpoint(bounds.max.y))
        };
        let (lists, labels) = rayon::join(
            || pack(collect(board, origin, &rings)),
            || Labels::build(board, &index, origin),
        );
        Self {
            serial: Serial::new(),
            board: board.clone(),
            bounds,
            outline: if outline.is_empty() { bounds } else { outline },
            origin,
            prims: lists.prims,
            chunks: lists.chunks,
            vertices: lists.vertices,
            indices: lists.indices,
            mesh_chunks: lists.mesh_chunks,
            parts: lists.parts,
            fills: lists.fills,
            spans: lists.marks.partition_point(|m| m.colour != Palette::Hole as u32) as u32,
            marks: lists.marks,
            mark_chunks: lists.mark_chunks,
            owners: lists.owners,
            labels,
            index,
            copper: copper(board),
        }
    }
}

/// The copper items of each net.
fn copper(board: &Board) -> Vec<Vec<Item>> {
    let tracks = (0..).zip(board.tracks.iter()).map(|(i, t)| (t.net, Item::Track(i)));
    let vias = (0..).zip(board.vias.iter()).map(|(i, v)| (v.net, Item::Via(i)));
    let parts = (0..).zip(board.footprints.iter());
    let pads = parts.flat_map(|(i, f)| (0..).zip(&f.pads).map(move |(k, p)| (p.net, Item::Pad(i, k))));
    let mut nets = vec![vec![]; board.nets.len()];
    for (net, item) in tracks.chain(vias).chain(pads).filter(|(net, _)| *net != NetId::NONE) {
        if let Some(n) = nets.get_mut(net.0 as usize) {
            n.push(item);
        }
    }
    nets
}
