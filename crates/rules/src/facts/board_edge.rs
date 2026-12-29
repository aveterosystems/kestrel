//! The edge of the board: what the drawings on its layer enclose, and where they fail to.
//!
//! Ported from `BuildBoardPolygonOutlines` in KiCad's `pcbnew/convert_shape_list_to_polygon.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Board, Footprint, LayerId, LayerKind, Nm, Pad, Point, Rect, Shape};

use crate::shape::{self, Area, Core, Outline, Part, RingFaultKind, Rings, Side};
use crate::{Item, ItemId};

/// How far the ends of two lines may be apart and still be joined.
const GAP: Nm = 10_000;

/// What is board and what is not.
pub struct BoardEdge {
    /// What the edge encloses. `None` when that is nothing.
    board: Option<Outline>,
    /// Each ring of the edge, and how many others are round it.
    rings: Vec<(Area, usize)>,
    /// What footprints cut out of it.
    holes: Outline,
    faults: Vec<EdgeFault>,
}

/// A place where the edge is not a clean outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeFault {
    pub kind: RingFaultKind,
    pub at: Point,
    /// The two drawings that do not meet or that cross. They are the same when one drawing stands alone.
    pub shapes: [ItemId; 2],
}

type Drawn<'a> = (ItemId, &'a Shape, Option<&'a Footprint>);

impl BoardEdge {
    /// Joins the drawings on the edge of a board, those in its footprints too.
    pub fn new(board: &Board) -> Self {
        let is_edge = |l: LayerId| {
            let layer = board.layers.get(l.0 as usize);
            layer.is_some_and(|l| l.kind == LayerKind::Edge)
        };
        let mut own: Vec<Drawn> = Vec::new();
        let mut in_footprints: Vec<Vec<Drawn>> = board.footprints.iter().map(|_| Vec::new()).collect();
        for id in ItemId::all(board) {
            match (id.find(board), id.footprint()) {
                (Some(Item::Shape(s, f)), Some(n)) if is_edge(s.layer) => in_footprints[n as usize].push((id, s, f)),
                (Some(Item::Shape(s, f)), None) if is_edge(s.layer) => own.push((id, s, f)),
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
        let fault = |fault: &shape::RingFault| EdgeFault {
            kind: fault.kind,
            at: fault.at,
            shapes: [own[fault.shapes.0].0, own[fault.shapes.1].0],
        };
        Self {
            faults: rings.faults.iter().map(fault).collect(),
            rings: nested(&rings.rings),
            board: (!rings.rings.is_empty()).then(|| Outline::new(vec![Part::area(rings.rings, 0.0)])),
            holes: Outline::new(holes),
        }
    }

    /// Where it is not a clean outline.
    pub fn faults(&self) -> &[EdgeFault] {
        &self.faults
    }

    /// Every side of it, with curves as short straight pieces.
    pub fn sides(&self) -> impl Iterator<Item = &Side> {
        let cut_out = self.holes.parts.iter().filter_map(|part| match &part.core {
            Core::Area(area) => Some(&**area),
            _ => None,
        });
        self.rings
            .iter()
            .map(|(ring, _)| ring)
            .chain(cut_out)
            .flat_map(Area::sides)
    }

    /// The box round what it encloses. The holes that footprints cut are not in it, as those of a part that is not
    /// placed yet lie beside the board.
    pub fn bounds(&self) -> Rect {
        Rect::around(self.rings.iter().flat_map(|(ring, _)| ring.sides()).map(|side| side.0))
    }

    /// The outermost rings, without the cut-outs in them.
    pub fn outer(&self) -> impl Iterator<Item = &Area> {
        self.rings.iter().filter(|(_, outer)| *outer == 0).map(|(ring, _)| ring)
    }

    /// Whether it encloses the whole board. It does not when a line is loose outside of every ring, as the
    /// rings may then be only the cut-outs.
    pub fn is_whole(&self) -> bool {
        let mut open = self.faults.iter().filter(|fault| fault.kind == RingFaultKind::Open);
        !self.rings.is_empty() && open.all(|fault| self.rings.iter().any(|(ring, _)| ring.contains(fault.at)))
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
    let is_outside = |p: &Pad| {
        let mut looks = p.looks(p.layers);
        !looks.any(|(_, pad)| inside.touches(&Outline::new(shape::pad(&pad, &f.place, 0))))
    };
    (rings.rings.len() > 1 || f.pads.iter().any(is_outside)).then_some(rings)
}
