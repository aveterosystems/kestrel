//! The edge of the board, and every piece of it by place.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_edge_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerKind, PadKind, Point, Shape};
use ecad_rules::shape::{self, Outline, Part};
use ecad_rules::{BoardEdge, EdgeFault, Item, ItemId};

use super::{Entry, Index};

pub(in crate::drc) struct Boundary {
    edge: BoardEdge,
    /// Every straight or round piece of the edge and of the margin, and slots, which are milled too.
    pub edges: Index,
}

impl Boundary {
    pub fn new(board: &Board, ids: &[ItemId]) -> Self {
        let mut edges: Vec<Entry> = Vec::new();
        for &id in ids {
            match id.find(board) {
                Some(Item::Shape(s, f)) => {
                    let kind = board.layers.get(s.layer.0 as usize).map(|l| l.kind);
                    if matches!(kind, Some(LayerKind::Edge | LayerKind::Margin)) {
                        edges.extend(pieces(id, s, f, kind == Some(LayerKind::Edge)));
                    }
                }
                Some(Item::Pad(f, p)) if p.kind == PadKind::Unplated && p.drill.is_some_and(|(w, h)| w != h) => {
                    let hole = shape::hole(p, &f.place).into_iter().collect();
                    edges.push(entry(id, hole));
                }
                _ => {}
            }
        }
        Self {
            edge: BoardEdge::new(board),
            edges: Index::new(edges),
        }
    }

    pub fn faults(&self) -> &[EdgeFault] {
        self.edge.faults()
    }

    /// Whether some of `outline` is on the board. Everything is when it has no edge.
    pub fn has(&self, outline: &Outline) -> bool {
        self.edge.has(outline)
    }

    /// Whether a place is on the board, if that has an edge.
    pub fn contains(&self, p: Point) -> Option<bool> {
        self.edge.contains(p)
    }
}

fn entry(id: ItemId, parts: Vec<Part>) -> Entry {
    let outline = Arc::new(Outline::new(parts));
    Entry { id, outline }
}

/// The lines of the edge have no width, as the mill runs along their middle.
fn pieces(id: ItemId, shape: &Shape, f: Option<&Footprint>, is_edge: bool) -> Vec<Entry> {
    let mut shape = shape.clone();
    if is_edge {
        shape.width = 0;
    }
    let parts = shape::drawing(&shape, &f.map(|f| f.place).unwrap_or_default());
    parts.into_iter().map(|part| entry(id, vec![part])).collect()
}
