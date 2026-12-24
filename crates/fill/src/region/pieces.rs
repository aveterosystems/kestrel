//! Which holes belong to which outline, and outlines without holes for files that have none.
//!
//! The copper just left of a hole's leftmost corner is part of the same piece as the hole, so
//! the nearest edge to the left tells both which piece that is and where to cut to it. KiCad's
//! `fractureSingle` in `libs/kimath/src/geometry/shape_poly_set.cpp` cuts at the same places.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Point, Rect};

use super::locate::Locator;
use super::{Region, ring_area};
use crate::outline::Ring;

/// A cut from the leftmost corner of a hole to the edge it meets first on the left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    /// The hole, and the place of its leftmost corner.
    hole: usize,
    corner: usize,
    /// The ring and edge it runs to, and the point there.
    ring: usize,
    edge: usize,
    at: Point,
}

/// One outline and the holes in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Piece {
    /// The outline first.
    pub rings: Vec<Ring>,
    cuts: Vec<Cut>,
}

impl Piece {
    pub fn bounds(&self) -> Rect {
        self.rings
            .first()
            .map_or(Rect::EMPTY, |r| Rect::around(r.iter().copied()))
    }
}

/// The corner furthest to the left, which is where a hole is cut open.
fn leftmost(ring: &Ring) -> (usize, Point) {
    let corners = ring.iter().copied().enumerate();
    corners.min_by_key(|(_, p)| p.x).unwrap_or((0, Point::ZERO))
}

impl Region {
    /// The outlines with the holes that belong to each.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        // For each ring, its piece and its place there.
        let mut owner: Vec<Option<(usize, usize)>> = vec![None; self.rings.len()];
        let mut holes = Vec::new();
        for (n, ring) in self.rings.iter().enumerate() {
            if ring_area(ring) >= 0.0 {
                owner[n] = Some((pieces.len(), 0));
                pieces.push(Piece {
                    rings: vec![ring.clone()],
                    cuts: Vec::new(),
                });
            } else {
                holes.push((leftmost(ring), n));
            }
        }
        if holes.is_empty() {
            return pieces;
        }
        let edges = Locator::new(&self.rings);
        // From left to right, so that whatever a hole meets already has its piece.
        holes.sort_by_key(|((_, p), _)| (p.x, p.y));
        for ((corner, p), n) in holes {
            let Some((ring, edge, at)) = left_of(p, &edges, &owner) else {
                continue;
            };
            let Some((piece, place)) = owner[ring] else { continue };
            let piece_rings = &mut pieces[piece];
            owner[n] = Some((piece, piece_rings.rings.len()));
            piece_rings.cuts.push(Cut {
                hole: piece_rings.rings.len(),
                corner,
                ring: place,
                edge,
                at,
            });
            piece_rings.rings.push(self.rings[n].clone());
        }
        pieces
    }
}

/// The nearest edge to the left of a point, among rings that have an owner.
fn left_of(p: Point, edges: &Locator, owner: &[Option<(usize, usize)>]) -> Option<(usize, usize, Point)> {
    let mut best: Option<(Nm, usize, usize)> = None;
    for e in edges.near(p.y) {
        let reaches = e.a.y.min(e.b.y) <= p.y && p.y <= e.a.y.max(e.b.y);
        if !reaches || e.a.x.min(e.b.x) > p.x || owner[e.ring as usize].is_none() {
            continue;
        }
        let x = e.x_at(p.y);
        if x <= p.x && best.is_none_or(|(b, ..)| x > b) {
            best = Some((x, e.ring as usize, e.from as usize));
        }
    }
    best.map(|(x, ring, edge)| (ring, edge, Point::new(x, p.y)))
}

/// A walk round one ring that has got as far as `step` corners from `start`.
struct Walk {
    ring: usize,
    start: usize,
    step: usize,
    /// The next cut to look at, among those that start from this ring.
    cut: usize,
    /// Where to go back to when the walk is done.
    back: Option<Point>,
}

impl Walk {
    fn new(ring: usize, start: usize, back: Option<Point>, cuts: &[Cut]) -> Walk {
        Walk {
            ring,
            start,
            step: 0,
            cut: first_cut(cuts, start),
            back,
        }
    }
}

/// The first of a ring's cuts at a corner or after it.
fn first_cut(cuts: &[Cut], corner: usize) -> usize {
    cuts.partition_point(|c| c.edge < corner)
}

/// For each ring, the cuts that start from it in the order a walk round it meets them.
fn cuts_by_ring(piece: &Piece) -> Vec<Vec<Cut>> {
    let mut by_ring: Vec<Vec<Cut>> = vec![Vec::new(); piece.rings.len()];
    for cut in &piece.cuts {
        by_ring[cut.ring].push(*cut);
    }
    for (cuts, ring) in by_ring.iter_mut().zip(&piece.rings) {
        cuts.sort_by(|a, b| {
            let along = |c: &Cut| ring[c.edge].distance(c.at);
            a.edge.cmp(&b.edge).then(along(a).total_cmp(&along(b)))
        });
    }
    by_ring
}

/// The piece as one outline, with a cut of no width to each hole.
pub(crate) fn cut_open(piece: &Piece) -> Ring {
    let count = piece.rings.iter().map(Vec::len).sum::<usize>() + 3 * piece.cuts.len();
    let mut out = Ring::with_capacity(count);
    let Some(first) = piece.rings.first().and_then(|r| r.first()) else {
        return out;
    };
    let cuts = cuts_by_ring(piece);
    out.push(*first);
    // A stack of its own, because thousands of holes in a row may each hang on the one before.
    let mut walks = vec![Walk::new(0, 0, None, &cuts[0])];
    while let Some(walk) = walks.last_mut() {
        let ring = &piece.rings[walk.ring];
        let corner = |step: usize| (walk.start + step) % ring.len();
        let next = cuts[walk.ring].get(walk.cut);
        if let Some(cut) = next.filter(|c| c.edge == corner(walk.step)) {
            walk.cut += 1;
            out.extend([cut.at, piece.rings[cut.hole][cut.corner]]);
            walks.push(Walk::new(cut.hole, cut.corner, Some(cut.at), &cuts[cut.hole]));
        } else if walk.step + 1 < ring.len() {
            let here = corner(walk.step + 1);
            walk.step += 1;
            // The cuts of a walk that does not start at corner 0 wrap round with it.
            walk.cut = first_cut(&cuts[walk.ring], here);
            out.push(ring[here]);
        } else {
            if let Some(back) = walk.back {
                out.extend([ring[walk.start], back]);
            }
            walks.pop();
        }
    }
    out
}
