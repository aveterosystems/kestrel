//! Finding the items in a place.

use ecad_model::{Board, Footprint, LayerId, LayerKind, LayerSet, Nm, PadKind, PadShape, Placement, Point, Rect};
use ecad_model::{Shape, ShapeKind, Text, Track, TrackShape};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use super::pad::{pad_middle, upright_outline};
use super::{Item, Strokes, place_of, text_box};
use crate::outline::TOLERANCE;
use crate::settings::PadId;

/// An item with where it is.
#[derive(Clone)]
pub(crate) struct Entry<'a> {
    pub item: Item<'a>,
    /// Holds all of its copper, its hole and its line.
    pub bounds: Rect,
    /// Where it may be in the way.
    pub layers: LayerSet,
    /// Part of the board's edge, which every layer keeps away from.
    pub edge: Option<EdgeLine>,
    /// How a text is written.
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
    /// `strokes` says how a text is written.
    pub fn new(board: &'a Board, strokes: &dyn Fn(&Text, Option<&Footprint>) -> Strokes) -> Self {
        let copper: LayerSet = board.copper().collect();
        let mut gather = Gather {
            board,
            copper,
            strokes,
            entries: Vec::new(),
        };
        gather.tracks();
        for (n, footprint) in board.footprints.iter().enumerate() {
            gather.footprint(n as u32, footprint);
        }
        board.shapes.iter().for_each(|s| gather.shape(None, s));
        board.texts.iter().for_each(|t| gather.text(None, t));
        let entries = gather.entries;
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
}

struct Gather<'a, 'b> {
    board: &'a Board,
    copper: LayerSet,
    strokes: &'b dyn Fn(&Text, Option<&Footprint>) -> Strokes,
    entries: Vec<Entry<'a>>,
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
fn pad_reach(pad: &ecad_model::Pad) -> f64 {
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

impl<'a> Gather<'a, '_> {
    fn add(&mut self, item: Item<'a>, bounds: Rect, layers: LayerSet) {
        self.entries.push(Entry {
            item,
            bounds,
            layers,
            edge: None,
            strokes: Strokes::default(),
        });
    }

    fn tracks(&mut self) {
        for track in self.board.tracks.iter() {
            let layers = std::iter::once(track.layer).collect();
            self.add(Item::Track(track), track_bounds(track), layers);
        }
        for via in self.board.vias.iter() {
            let span = self.copper.iter().filter(|l| (via.span.0..=via.span.1).contains(l));
            let layers = span.collect();
            self.add(Item::Via(via), round(via.at, via.size.max(via.drill) / 2), layers);
        }
    }

    fn footprint(&mut self, index: u32, footprint: &'a Footprint) {
        for (n, pad) in footprint.pads.iter().enumerate() {
            let id = PadId {
                footprint: index,
                index: n as u32,
            };
            let mut layers = LayerSet(pad.layers.0 & self.copper.0);
            if pad.drill.is_some() && matches!(pad.kind, PadKind::Through | PadKind::Unplated) {
                layers = self.copper;
            }
            let bounds = round(pad_middle(footprint, pad), pad_reach(pad).ceil() as Nm);
            self.add(Item::Pad(footprint, pad, id), bounds, layers);
        }
        let shown = ["Reference", "Value"];
        let named = footprint.properties.iter().filter(|p| shown.contains(&&*p.name));
        let texts = named.filter_map(|p| p.text.as_ref()).chain(&footprint.texts);
        texts.for_each(|t| self.text(Some(footprint), t));
        footprint.shapes.iter().for_each(|s| self.shape(Some(footprint), s));
    }

    fn shape(&mut self, footprint: Option<&'a Footprint>, shape: &'a Shape) {
        let edge = match self.board.layers.get(shape.layer.0 as usize).map(|l| l.kind) {
            Some(LayerKind::Edge) => Some(EdgeLine::Cut),
            Some(LayerKind::Margin) => Some(EdgeLine::Margin),
            _ => None,
        };
        // An edge is in the way on every layer, those without copper too.
        let layers = match edge {
            Some(_) => LayerSet(u128::MAX),
            None => std::iter::once(shape.layer).collect(),
        };
        self.entries.push(Entry {
            item: Item::Shape(footprint, shape),
            bounds: shape_bounds(shape, &place_of(footprint)),
            layers,
            edge,
            strokes: Strokes::default(),
        });
    }

    /// Texts off copper only matter where they are cut out of an area.
    fn text(&mut self, footprint: Option<&'a Footprint>, text: &'a Text) {
        if !text.visible || !(text.knockout || self.copper.contains(text.layer)) {
            return;
        }
        let strokes = (self.strokes)(text, footprint);
        let bounds = Rect::around(text_box(text, &strokes, footprint, 0).into_iter().flatten());
        self.entries.push(Entry {
            item: Item::Text(footprint, text),
            bounds,
            layers: std::iter::once(text.layer).collect(),
            edge: None,
            strokes,
        });
    }
}
