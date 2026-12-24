//! What a way along the surface cannot cross: the edge of the board, slots and holes, and tracks.

use std::sync::Arc;

use ecad_model::{Arc3, Fill, LayerId, LayerKind, Nm, PadKind, Point, Rect};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Item, ItemId};

use super::legs::Leg;
use super::round::Round;
use crate::drc::Scene;
use crate::drc::scene::{Entry, Index};

/// Ways that miss an edge by less than this only touch it, as places are whole nanometres.
const TOUCH: Nm = 100;

/// How near to its ends a way may meet a round edge that it touches or starts from.
const END: f64 = 1_000.0;

pub(super) struct Barriers<'s, 'a> {
    scene: &'s Scene<'a>,
    /// Lines and arcs without a width.
    edges: Index,
}

impl<'s, 'a> Barriers<'s, 'a> {
    /// `None` when the edge of the board does not close, as nobody knows then where its surface ends.
    pub fn new(scene: &'s Scene<'a>) -> Option<Self> {
        scene.boundary.contains(Point::ZERO)?;
        let entries = ItemId::all(scene.board).flat_map(|id| {
            let parts = scene.item(id).map_or(Vec::new(), |item| edges_of(scene, item));
            parts.into_iter().map(move |part| {
                let outline = Arc::new(Outline::new(vec![part]));
                Entry { id, outline }
            })
        });
        let edges = Index::new(entries.collect());
        Some(Self { scene, edges })
    }

    /// Every straight or round piece of the edge.
    pub fn edges(&self) -> impl Iterator<Item = &Core> {
        self.edges
            .iter()
            .flat_map(|entry| &entry.outline.parts)
            .map(|part| &part.core)
    }

    /// The pieces of a round edge that have board beside them. Where two cut-outs overlap, a part of each edge is not
    /// there.
    pub fn bare(&self, arc: &Core) -> Vec<Round> {
        let Core::Arc(_, sweep) = arc else { return Vec::new() };
        let bounds = Part::new(arc.clone(), 0.0).bounds();
        let near = self.edges.near(&bounds, 0).flat_map(|edge| &edge.outline.parts);
        let mut pieces = Round(*sweep).pieces(near.map(|part| &part.core));
        pieces.retain(|piece| piece.beside(2.0 * TOUCH as f64).into_iter().any(|p| self.is_inside(p)));
        pieces
    }

    /// Whether a way between two places stays on the board.
    pub fn is_on_board(&self, from: Point, to: Point) -> bool {
        let mut near = self.edges.near(&Rect::around([from, to]), 0);
        let crossed = near.any(|edge| edge.outline.parts.iter().any(|part| crosses((from, to), &part.core)));
        // What crosses no edge is on the board or off it as a whole.
        !crossed && self.has(Point::new((from.x + to.x) / 2, (from.y + to.y) / 2))
    }

    /// The same for a way from or to copper on a layer. One that crosses a track goes over other copper.
    pub fn lets_through(&self, leg: &Leg, layer: LayerId) -> bool {
        let mut near = self.scene.layer(layer).near(&Rect::around([leg.from, leg.to]), 0);
        let is_crossed = near.any(|entry| match (entry.id, &entry.outline.parts[..]) {
            (
                ItemId::Track(_),
                [
                    Part {
                        core: Core::Line(a, b), ..
                    },
                ],
            ) => meet((leg.from, leg.to), (*a, *b)),
            _ => false,
        });
        !is_crossed && self.is_on_board(leg.from, leg.to)
    }

    /// Whether a place is on the board or at its edge.
    fn has(&self, p: Point) -> bool {
        let point = Outline::new(vec![Part::new(Core::Point(p), 0.0)]);
        let mut edges = self.edges.near(&point.bounds, TOUCH);
        edges.any(|edge| edge.outline.nearest(&point, TOUCH as f64).is_some()) || self.is_inside(p)
    }

    fn is_inside(&self, p: Point) -> bool {
        let is_drilled = |entry: &Entry| {
            matches!(self.scene.item(entry.id), Some(Item::Pad(_, pad)) if pad.kind == PadKind::Unplated)
                && entry.outline.contains(p)
        };
        let mut holes = self.scene.holes.near(&Rect::around([p]), 0);
        self.scene.boundary.contains(p) == Some(true) && !holes.any(is_drilled)
    }
}

/// The lines and arcs of the edge that an item draws, or that its hole leaves.
fn edges_of(scene: &Scene, item: Item) -> Vec<Part> {
    match item {
        Item::Shape(shape, _) if scene.kind(shape.layer) == Some(LayerKind::Edge) => {
            let mut shape = shape.clone();
            (shape.width, shape.fill) = (0, Fill::None);
            shape::drawing(&shape, &item.placement())
        }
        Item::Pad(footprint, pad) if pad.kind == PadKind::Unplated => {
            shape::hole(pad, &footprint.place).map_or(Vec::new(), |hole| round_hole(&hole))
        }
        _ => Vec::new(),
    }
}

/// The edge of a round hole, or of one that is longer one way.
fn round_hole(hole: &Part) -> Vec<Part> {
    let (a, b) = match hole.core {
        Core::Point(p) => (p, p),
        Core::Line(a, b) => (a, b),
        _ => return Vec::new(),
    };
    let radius = hole.radius.round() as Nm;
    if a == b {
        let across = Point::new(radius, 0);
        let (start, mid) = (a + across, a - across);
        return vec![Part::arc(Arc3 { start, mid, end: start }, 0.0)];
    }
    let (d, length) = (b - a, a.distance(b));
    let scaled = |v: Nm| (v as f64 * radius as f64 / length).round() as Nm;
    let (ahead, across) = (
        Point::new(scaled(d.x), scaled(d.y)),
        Point::new(-scaled(d.y), scaled(d.x)),
    );
    let end = |p: Point, ahead: Point| {
        let (start, mid, end) = (p + across, p + ahead, p - across);
        Part::arc(Arc3 { start, mid, end }, 0.0)
    };
    let side = |across: Point| Part::new(Core::Line(a + across, b + across), 0.0);
    vec![side(across), side(-across), end(a, -ahead), end(b, ahead)]
}

/// Whether a way goes through an edge, and does not only start at it, end at it or touch it.
fn crosses(way: (Point, Point), edge: &Core) -> bool {
    match edge {
        Core::Line(a, b) => ![*a, *b].iter().any(|end| [way.0, way.1].contains(end)) && meet(way, (*a, *b)),
        Core::Arc(_, sweep) => crosses_round(way, &Round(*sweep)),
        Core::Point(_) | Core::Area(_) => false,
    }
}

fn crosses_round((from, to): (Point, Point), round: &Round) -> bool {
    let length = from.distance(to);
    if length == 0.0 {
        return false;
    }
    let (dx, dy) = ((to.x - from.x) as f64 / length, (to.y - from.y) as f64 / length);
    let (ox, oy) = (from.x as f64 - round.0.cx, from.y as f64 - round.0.cy);
    let (nearest, passing) = (-(ox * dx + oy * dy), (ox * dy - oy * dx).abs());
    if passing > round.0.radius - TOUCH as f64 {
        return false;
    }
    let half = (round.0.radius * round.0.radius - passing * passing).sqrt();
    [nearest - half, nearest + half].into_iter().any(|along| {
        let angle = (oy + along * dy).atan2(ox + along * dx);
        (END..length - END).contains(&along) && round.at(angle).is_some()
    })
}

/// Whether two lines have a place in common, their ends included.
fn meet(a: (Point, Point), b: (Point, Point)) -> bool {
    let side = |(from, to): (Point, Point), p: Point| {
        let (d, v) = (to - from, p - from);
        (d.x as i128 * v.y as i128 - d.y as i128 * v.x as i128).signum()
    };
    let is_apart = side(a, b.0) * side(a, b.1) > 0 || side(b, a.0) * side(b, a.1) > 0;
    !is_apart && Rect::around([a.0, a.1]).intersects(&Rect::around([b.0, b.1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i64, y: i64) -> Point {
        Point::new(x * 1_000_000, y * 1_000_000)
    }

    #[test]
    fn ways_cross_edges_but_may_start_at_them_and_touch_them() {
        let line = Core::Line(at(0, 0), at(10, 0));
        assert!(crosses((at(5, -1), at(5, 1)), &line));
        assert!(!crosses((at(5, 1), at(6, 2)), &line));
        assert!(!crosses((at(10, 0), at(3, 4)), &line), "it starts at an end");
        assert!(!crosses((at(12, 0), at(15, 0)), &line), "it goes on after it");

        let hole = round_hole(&Part::new(Core::Point(at(0, 0)), 1e6));
        let circle = &hole[0].core;
        assert!(crosses((at(-3, 0), at(3, 0)), circle));
        assert!(crosses((at(1, 0), at(-3, 0)), circle), "it leaves on the other side");
        assert!(!crosses((at(-3, 1), at(3, 1)), circle), "it only touches");
        assert!(!crosses((at(1, 0), at(3, 0)), circle));
    }

    #[test]
    fn a_slot_has_two_sides_and_two_round_ends() {
        let slot = round_hole(&Part::new(Core::Line(at(0, 0), at(4, 0)), 1e6));
        let has = |p: Point| {
            let point = Outline::new(vec![Part::new(Core::Point(p), 0.0)]);
            Outline::new(slot.clone()).nearest(&point, 10.0).is_some()
        };
        assert_eq!(slot.len(), 4);
        for p in [at(2, 1), at(2, -1), at(-1, 0), at(5, 0)] {
            assert!(has(p), "{p:?}");
        }
        assert!(!has(at(1, 0)));
    }
}
