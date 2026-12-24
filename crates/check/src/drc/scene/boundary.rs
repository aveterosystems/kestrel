//! The edge of the board: what the drawings on its layer enclose, and where they fail to.
//!
//! Ported from `BuildBoardPolygonOutlines` in KiCad's `pcbnew/convert_shape_list_to_polygon.cpp` and
//! from `pcbnew/drc/drc_test_provider_edge_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerKind, Nm, PadKind, Point, Shape};
use ecad_rules::shape::{self, Area, Outline, Part, RingFaultKind, Rings};
use ecad_rules::{Item, ItemId};

use super::{Entry, Index};

/// How far the ends of two lines may be apart and still be joined.
const GAP: Nm = 10_000;

pub(in crate::drc) struct Boundary {
    /// What the edge encloses. `None` when that is nothing.
    board: Option<Outline>,
    /// Each ring of the edge, and how many others are round it.
    rings: Vec<(Area, usize)>,
    /// What footprints cut out of it.
    holes: Outline,
    pub faults: Vec<Fault>,
    /// Every straight or round piece of the edge and of the margin, and slots, which are milled too.
    pub edges: Index,
}

/// A place where the edge is not a clean outline.
pub(in crate::drc) struct Fault {
    pub kind: RingFaultKind,
    pub at: Point,
    pub shapes: [ItemId; 2],
}

type Drawn<'a> = (ItemId, &'a Shape, Option<&'a Footprint>);

impl Boundary {
    pub fn new(board: &Board, ids: &[ItemId]) -> Self {
        let mut edges: Vec<Entry> = Vec::new();
        let mut own: Vec<Drawn> = Vec::new();
        let mut in_footprints: Vec<Vec<Drawn>> = board.footprints.iter().map(|_| Vec::new()).collect();
        for &id in ids {
            match id.find(board) {
                Some(Item::Shape(s, f)) => {
                    let kind = board.layers.get(s.layer.0 as usize).map(|l| l.kind);
                    if matches!(kind, Some(LayerKind::Edge | LayerKind::Margin)) {
                        edges.extend(pieces(id, s, f, kind == Some(LayerKind::Edge)));
                    }
                    if kind == Some(LayerKind::Edge) {
                        match id.footprint() {
                            Some(n) => in_footprints[n as usize].push((id, s, f)),
                            None => own.push((id, s, f)),
                        }
                    }
                }
                Some(Item::Pad(f, p)) if p.kind == PadKind::Unplated && p.drill.is_some_and(|(w, h)| w != h) => {
                    let hole = shape::hole(p, &f.place).into_iter().collect();
                    edges.push(entry(id, hole));
                }
                _ => {}
            }
        }
        let mut holes = Vec::new();
        for (f, drawn) in board.footprints.iter().zip(in_footprints) {
            match cut_out(f, &drawn) {
                Some(rings) => holes.push(Part::area(rings.rings, 0.0)),
                None => own.extend(drawn),
            }
        }
        let rings = close(&own);
        let fault = |fault: &shape::RingFault| Fault {
            kind: fault.kind,
            at: fault.at,
            shapes: [own[fault.shapes.0].0, own[fault.shapes.1].0],
        };
        Self {
            faults: rings.faults.iter().map(fault).collect(),
            rings: nested(&rings.rings),
            board: (!rings.rings.is_empty()).then(|| Outline::new(vec![Part::area(rings.rings, 0.0)])),
            holes: Outline::new(holes),
            edges: Index::new(edges),
        }
    }

    /// Whether some of `outline` is on the board. Everything is when it has no edge.
    pub fn has(&self, outline: &Outline) -> bool {
        self.board.as_ref().is_none_or(|board| board.touches(outline))
    }

    /// Whether a place is on the board, if that has an edge.
    pub fn contains(&self, p: Point) -> Option<bool> {
        self.board.as_ref()?;
        // Counting the rings would put board where two cut-outs overlap.
        let round_it = self.rings.iter().filter(|(ring, _)| ring.contains(p));
        let innermost = round_it.map(|(_, outer)| outer).max();
        Some(innermost.is_some_and(|outer| outer % 2 == 0) && !self.holes.contains(p))
    }
}

fn nested(rings: &[Vec<Point>]) -> Vec<(Area, usize)> {
    let areas: Vec<Area> = rings.iter().map(|ring| Area::new(vec![ring.clone()])).collect();
    let outer = |n: usize| {
        let others = areas.iter().enumerate().filter(|(other, _)| *other != n);
        others
            .filter(|(_, other)| rings[n].iter().all(|&p| other.contains(p)))
            .count()
    };
    let counts: Vec<usize> = (0..areas.len()).map(outer).collect();
    areas.into_iter().zip(counts).collect()
}

fn close(drawn: &[Drawn]) -> Rings {
    let shapes: Vec<_> = drawn
        .iter()
        .map(|&(_, s, f)| (s, f.map(|f| f.place).unwrap_or_default()))
        .collect();
    shape::close(&shapes, GAP)
}

/// Edges in a footprint are cut-outs when they close and some pad is outside, or when there are
/// several. Otherwise they are a part of the outline of the board.
fn cut_out(f: &Footprint, drawn: &[Drawn]) -> Option<Rings> {
    let rings = close(drawn);
    if rings.rings.is_empty() || !rings.faults.is_empty() {
        return None;
    }
    let inside = Outline::new(vec![Part::area(rings.rings.clone(), 0.0)]);
    let is_outside = |p| !inside.touches(&Outline::new(shape::pad(p, &f.place, 0)));
    (rings.rings.len() > 1 || f.pads.iter().any(is_outside)).then_some(rings)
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
