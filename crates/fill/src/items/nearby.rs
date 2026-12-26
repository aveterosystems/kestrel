//! Finding the items in a place.

use ecad_model::{Footprint, LayerId, LayerKind, LayerSet, Machining, Nm, PadKind, PadShape, Placement, Point, Rect};
use ecad_model::{Pad, Shape, ShapeKind, Text, Track, TrackShape};
use ecad_rules::shape::Strokes;
use ecad_rules::{Constraint, Item, ItemId, Rules};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use super::pad::{pad_middle, upright_outline};
use super::{place_of, text_box};
use crate::outline::TOLERANCE;

/// An item with where it is.
#[derive(Clone)]
pub(crate) struct Entry<'a> {
    pub id: ItemId,
    pub item: Item<'a>,
    /// Holds all of its copper, its hole and its line.
    pub bounds: Rect,
    /// Where it may be in the way.
    pub layers: LayerSet,
    /// Part of the board's edge, which every layer keeps away from.
    pub edge: Option<EdgeLine>,
    /// The lines of a text, where they are on the board.
    pub strokes: Strokes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EdgeLine {
    /// The middle of the line is the edge.
    Cut,
    /// The whole width of the line is outside.
    Margin,
}

type Boxed = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// Every item of a board that copper may have to keep away from, areas left out.
pub(crate) struct Nearby<'a> {
    entries: Vec<Entry<'a>>,
    tree: RTree<Boxed>,
}

fn corners(r: &Rect) -> ([f64; 2], [f64; 2]) {
    let corner = |p: Point| [p.x as f64, p.y as f64];
    (corner(r.min), corner(r.max))
}

impl<'a> Nearby<'a> {
    pub fn new(rules: &'a Rules) -> Self {
        let copper: LayerSet = rules.board().copper().collect();
        let entries = ItemId::all(rules.board()).filter_map(|id| entry(rules, id, copper));
        let entries: Vec<Entry> = entries.collect();
        let boxes = entries.iter().enumerate().filter(|(_, e)| !e.bounds.is_empty());
        let boxes = boxes.map(|(n, e)| {
            let (min, max) = corners(&e.bounds);
            Boxed::new(Rectangle::from_corners(min, max), n)
        });
        let tree = RTree::bulk_load(boxes.collect());
        Self { entries, tree }
    }

    /// The items on a layer that reach into a box, in the order of the board.
    pub fn within(&self, area: &Rect, layer: LayerId) -> Vec<&Entry<'a>> {
        if area.is_empty() {
            return Vec::new();
        }
        let (min, max) = corners(area);
        let found = self.tree.locate_in_envelope_intersecting(AABB::from_corners(min, max));
        let mut found: Vec<usize> = found.map(|b| b.data).collect();
        found.sort_unstable();
        let entries = found.into_iter().map(|n| &self.entries[n]);
        entries.filter(|e| e.layers.contains(layer)).collect()
    }

    pub fn all(&self) -> &[Entry<'a>] {
        &self.entries
    }

    /// Where an item is, and on which layers.
    pub fn place(rules: &Rules, id: ItemId) -> Option<(Rect, LayerSet)> {
        let entry = entry(rules, id, rules.board().copper().collect())?;
        Some((entry.bounds, entry.layers))
    }
}

fn round(centre: Point, radius: Nm) -> Rect {
    Rect::around([centre]).grown(radius + TOLERANCE)
}

fn track_bounds(track: &Track) -> Rect {
    let points = match track.shape {
        TrackShape::Line { start, end } => vec![start, end],
        TrackShape::Arc(arc) => arc.flatten(TOLERANCE),
    };
    Rect::around(points).grown(track.width / 2 + 2 * TOLERANCE)
}

fn shape_bounds(shape: &Shape, place: &Placement) -> Rect {
    let points = match &shape.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(arc) => arc.flatten(TOLERANCE),
        ShapeKind::Circle { centre, radius } => {
            return round(place.apply(*centre), radius + shape.width / 2);
        }
        ShapeKind::Rect { a, b, .. } => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)],
        ShapeKind::Polygon(rings) => rings.iter().flatten().copied().collect(),
        ShapeKind::Bezier(points) => points.to_vec(),
    };
    Rect::around(points.into_iter().map(|p| place.apply(p))).grown(shape.width / 2 + 2 * TOLERANCE)
}

/// How far a pad and its hole reach from the pad's middle.
fn pad_reach(pad: &Pad) -> f64 {
    let copper = match pad.shape {
        PadShape::Custom { .. } | PadShape::Trapezoid { .. } => {
            let corners = upright_outline(pad, 0).into_iter().flatten();
            corners.map(|p| p.distance(Point::ZERO)).fold(0.0, f64::max)
        }
        PadShape::Circle => pad.size.0 as f64 / 2.0,
        _ => (pad.size.0 as f64).hypot(pad.size.1 as f64) / 2.0,
    };
    let (w, h) = pad.drill.unwrap_or_default();
    copper.max(w.max(h) as f64 / 2.0 + pad.offset.distance(Point::ZERO))
}

fn widest_cut(machining: &Option<Box<Machining>>) -> Nm {
    machining.as_ref().map_or(0, |machining| machining.widest())
}

/// Where a pad is on any layer, with its hole and what is drilled out of it again.
fn pad_bounds(footprint: &Footprint, pad: &Pad) -> Rect {
    let looks = pad
        .looks(LayerSet(u128::MAX))
        .map(|(_, pad)| round(pad_middle(footprint, &pad), pad_reach(&pad).ceil() as Nm));
    let hole = round(footprint.place.apply(pad.at), widest_cut(&pad.machining) / 2);
    looks.fold(hole, |all, look| all.union(look))
}

/// `None` for what no area has to mind: other areas, which are seen to apart, and what cannot be seen.
fn entry(rules: &Rules, id: ItemId, copper: LayerSet) -> Option<Entry<'_>> {
    let board = rules.board();
    let item = id.find(board)?;
    let mut entry = Entry {
        id,
        item,
        bounds: Rect::EMPTY,
        layers: item.layers(board),
        edge: None,
        strokes: Strokes::default(),
    };
    match item {
        Item::Track(track) => entry.bounds = track_bounds(track),
        Item::Via(via) => {
            let widest = via.widest().max(via.drill).max(widest_cut(&via.machining));
            entry.bounds = round(via.at, widest / 2);
        }
        Item::Pad(footprint, pad) => {
            entry.bounds = pad_bounds(footprint, pad);
            entry.layers = match pad.kind {
                PadKind::Through | PadKind::Unplated if pad.drill.is_some() => copper,
                _ => LayerSet(pad.layers.0 & copper.0),
            };
        }
        Item::Shape(shape, footprint) => {
            entry.bounds = shape_bounds(shape, &place_of(footprint));
            entry.edge = match board.layers.get(shape.layer.0 as usize).map(|l| l.kind) {
                Some(LayerKind::Edge) => Some(EdgeLine::Cut),
                Some(LayerKind::Margin) => Some(EdgeLine::Margin),
                _ => None,
            };
            // An edge is in the way on every layer, those without copper too.
            if entry.edge.is_some() {
                entry.layers = LayerSet(u128::MAX);
            }
        }
        Item::Text(text, footprint) => {
            if !counts(id, text, footprint, copper) {
                return None;
            }
            if text.outlines.is_none() {
                entry.strokes = rules.strokes(text, footprint);
            }
            entry.bounds = Rect::around(text_box(text, &entry.strokes, footprint, 0).into_iter().flatten());
        }
        // Only the project's own rules keep areas away from whole footprints.
        Item::Footprint(footprint) if rules.has_custom(Constraint::PhysicalClearance) => {
            let courtyards = rules.courtyards(footprint);
            let both = courtyards.top.iter().chain(&courtyards.bottom);
            entry.bounds = both.fold(Rect::EMPTY, |all, outline| all.union(outline.bounds));
            entry.layers = copper;
        }
        Item::Footprint(_) | Item::Zone(..) | Item::ViaHole(_) | Item::PadHole(..) => return None,
    }
    Some(entry)
}

/// Texts off copper only matter where they are cut out of an area, and of the properties of a
/// footprint only these two do.
fn counts(id: ItemId, text: &Text, footprint: Option<&Footprint>, copper: LayerSet) -> bool {
    let is_minded = match id {
        ItemId::PropertyText(_, n) => footprint
            .and_then(|f| f.properties.get(n as usize))
            .is_some_and(|property| matches!(&*property.name, "Reference" | "Value")),
        _ => true,
    };
    is_minded && text.visible && (text.knockout || copper.contains(text.layer))
}
