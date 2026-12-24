//! One piece of copper: where it came from on the board, its shape on each layer and what it touches.

use std::sync::Arc;

use ecad_model::*;

use crate::pour::Pour;
use crate::solid::{self, Solid};

/// Where a piece of copper is in the lists of a [`Board`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemId {
    Track(usize),
    Via(usize),
    Pad {
        footprint: usize,
        pad: usize,
    },
    /// Copper drawn on the board itself.
    Shape(usize),
    /// Copper drawn in a footprint. As in KiCad it joins nothing, so it can only be part of a short.
    Drawn {
        footprint: usize,
        shape: usize,
    },
    /// One filled piece of a zone.
    Fill {
        zone: usize,
        fill: usize,
    },
}

/// A place in the list of items. It stays the same while the item does, whatever happens to its [`ItemId`].
pub(crate) type Slot = u32;

#[derive(Clone, Debug)]
enum Copper {
    Solids(Vec<Solid>),
    Pour(Arc<Pour>),
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub id: ItemId,
    /// As the board has it.
    pub net: NetId,
    /// What it counts as, which may come from what it is joined to.
    pub carried: NetId,
    /// Its shape, and on which layers. A hole with rings has two: the rings, and its plated wall
    /// on the layers without one.
    parts: Vec<(LayerSet, Copper)>,
    /// Every layer it has copper on.
    pub layers: LayerSet,
    /// Where touching it joins it.
    // shortcut: a pad with no plated hole joins on its first layer only, as in KiCad, since nothing
    // links its sides. Make an item of each side if copper on the other one has to join too.
    joins: LayerSet,
    pub bounds: Rect,
    /// Where lines of the ratsnest may end.
    pub anchors: Vec<Point>,
    /// Everything it shares a point of copper with, whatever the net.
    pub touching: Vec<Slot>,
    /// Which cluster of its net it is in.
    pub cluster: u32,
    /// The end that leads nowhere.
    pub loose: Option<Point>,
}

impl Item {
    /// `None` when there is no copper there. `copper` holds the board's copper layers.
    pub fn new(id: ItemId, board: &Board, copper: LayerSet) -> Option<Self> {
        match id {
            ItemId::Track(i) => Some(Self::track(id, board.tracks.get(i)?)),
            ItemId::Via(i) => Some(Self::via(id, board.vias.get(i)?)),
            ItemId::Pad { footprint, pad } => {
                let footprint = board.footprints.get(footprint)?;
                Self::pad(id, footprint.pads.get(pad)?, &footprint.place, copper)
            }
            ItemId::Shape(i) => {
                let shape = board.shapes.get(i)?;
                let on_board = Placement::default();
                copper.contains(shape.layer).then(|| Self::shape(id, shape, &on_board))
            }
            ItemId::Drawn { footprint, shape } => {
                let footprint = board.footprints.get(footprint)?;
                let shape = footprint.shapes.get(shape).filter(|s| copper.contains(s.layer))?;
                let mut item = Self::shape(id, shape, &footprint.place);
                (item.net, item.carried) = (NetId::NONE, NetId::NONE);
                item.joins = LayerSet::default();
                Some(item)
            }
            ItemId::Fill { zone, fill } => {
                let zone = board.zones.get(zone)?;
                let fill = zone.fills.get(fill).filter(|f| copper.contains(f.layer))?;
                Self::fill(id, zone.net, fill)
            }
        }
    }

    fn with(id: ItemId, net: NetId, layers: LayerSet, copper: Copper, anchors: Vec<Point>) -> Self {
        Self {
            id,
            net,
            carried: net,
            bounds: copper.bounds(),
            parts: vec![(layers, copper)],
            layers,
            joins: layers,
            anchors,
            touching: Vec::new(),
            cluster: 0,
            loose: None,
        }
    }

    fn track(id: ItemId, track: &Track) -> Self {
        let (start, end) = match track.shape {
            TrackShape::Line { start, end } => (start, end),
            TrackShape::Arc(arc) => (arc.start, arc.end),
        };
        let copper = Copper::Solids(vec![solid::track(track)]);
        let layers = LayerSet::from_iter([track.layer]);
        Self::with(id, track.net, layers, copper, vec![start, end])
    }

    fn via(id: ItemId, via: &Via) -> Self {
        let copper = Copper::Solids(vec![Solid::disc(via.at, via.size as f64 / 2.0)]);
        let mut item = Self::with(id, via.net, via.pads, copper, vec![via.at]);
        let span: LayerSet = (via.span.0.0..=via.span.1.0).map(LayerId).collect();
        item.add_barrel(Solid::disc(via.at, via.drill as f64 / 2.0), span);
        item
    }

    fn pad(id: ItemId, pad: &Pad, place: &Placement, copper: LayerSet) -> Option<Self> {
        let layers = LayerSet(pad.layers.0 & copper.0);
        if layers == LayerSet::default() && pad.kind != PadKind::Through {
            return None;
        }
        let solids = Copper::Solids(solid::pad(pad, place));
        let mut item = Self::with(id, pad.net, layers, solids, vec![solid::pad_centre(pad, place)]);
        if let (PadKind::Through, Some(hole)) = (pad.kind, solid::pad_hole(pad, place)) {
            item.add_barrel(hole, copper);
        }
        if pad.kind != PadKind::Through {
            item.joins = layers.iter().take(1).collect();
        }
        Some(item)
    }

    fn shape(id: ItemId, shape: &Shape, place: &Placement) -> Self {
        let mut solids = Vec::new();
        solid::shape(shape, place, &mut solids);
        let layers = LayerSet::from_iter([shape.layer]);
        Self::with(id, shape.net, layers, Copper::Solids(solids), shape_anchors(shape))
    }

    fn fill(id: ItemId, net: NetId, fill: &ZoneFill) -> Option<Self> {
        let pour = Pour::new(&fill.outline)?;
        let anchors = vec![pour.start];
        let layers = LayerSet::from_iter([fill.layer]);
        Some(Self::with(id, net, layers, Copper::Pour(Arc::new(pour)), anchors))
    }

    /// `span` holds every layer the hole runs through.
    fn add_barrel(&mut self, wall: Solid, span: LayerSet) {
        let bare = LayerSet(span.0 & !self.layers.0);
        if bare != LayerSet::default() {
            self.bounds = self.bounds.union(wall.bounds);
            self.layers.0 |= bare.0;
            self.joins.0 |= bare.0;
            self.parts.push((bare, Copper::Solids(vec![wall])));
        }
    }

    pub fn first_layer(&self) -> Option<LayerId> {
        self.layers.iter().next()
    }

    pub fn is_fill(&self) -> bool {
        matches!(self.id, ItemId::Fill { .. })
    }

    pub fn is_pad(&self) -> bool {
        matches!(self.id, ItemId::Pad { .. })
    }

    /// Whether its net is the user's word, rather than taken from what it touches.
    // shortcut: KiCad also keeps the net of vias marked as free, which the model does not hold. Ask
    // here once it does.
    fn is_fixed(&self) -> bool {
        self.is_pad() || self.is_fill()
    }

    /// Whether touching joins the two, as it does unless both hold on to nets of their own.
    pub fn may_join(&self, other: &Self) -> bool {
        self.joins.0 & other.joins.0 != 0 && !(self.is_fixed() && other.is_fixed() && self.net != other.net)
    }

    /// The first layer on which the two share a point of copper.
    pub fn meets(&self, other: &Self) -> Option<LayerId> {
        let pairs = self.parts.iter().flat_map(|a| other.parts.iter().map(move |b| (a, b)));
        pairs
            .filter_map(|((on, a), (layers, b))| {
                let layer = LayerSet(on.0 & layers.0).iter().next()?;
                a.touches(b).then_some(layer)
            })
            .min()
    }

    /// Whether its copper on some of `layers` comes within `reach` of a point.
    pub fn covers(&self, p: Point, reach: f64, layers: LayerSet) -> bool {
        let spot = Solid::disc(p, reach);
        self.parts
            .iter()
            .any(|(on, copper)| on.0 & layers.0 != 0 && copper.touches_solid(&spot))
    }

    /// Half as wide as the line that a track is drawn with.
    pub fn half_width(&self) -> f64 {
        match &self.parts[..] {
            [(_, Copper::Solids(solids)), ..] => solids.first().map_or(0.0, |s| s.radius),
            _ => 0.0,
        }
    }

    /// The filled copper of a zone's piece.
    pub fn pour(&self) -> Option<&Pour> {
        match self.parts.first()? {
            (_, Copper::Pour(pour)) => Some(pour),
            _ => None,
        }
    }
}

impl Copper {
    fn bounds(&self) -> Rect {
        match self {
            Self::Solids(solids) => solids.iter().fold(Rect::EMPTY, |all, s| all.union(s.bounds)),
            Self::Pour(pour) => pour.bounds,
        }
    }

    fn touches_solid(&self, solid: &Solid) -> bool {
        match self {
            Self::Solids(solids) => solids.iter().any(|s| s.touches(solid)),
            Self::Pour(pour) => pour.touches(solid),
        }
    }

    fn touches(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Pour(a), Self::Pour(b)) => a.touches_pour(b),
            (Self::Solids(solids), copper) | (copper, Self::Solids(solids)) => {
                solids.iter().any(|s| copper.touches_solid(s))
            }
        }
    }
}

/// Ported from `PCB_SHAPE::GetConnectionPoints` in KiCad's `pcbnew/pcb_shape.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors.
fn shape_anchors(shape: &Shape) -> Vec<Point> {
    let filled = shape.fill == Fill::Solid;
    let middle = |r: Rect| Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
    match &shape.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(arc) => vec![arc.mid, arc.start, arc.end],
        ShapeKind::Bezier([start, .., end]) => vec![*start, *end],
        ShapeKind::Circle { centre, .. } if filled => vec![*centre],
        ShapeKind::Circle { centre, radius } => [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .map(|(x, y)| *centre + Point::new(x * radius, y * radius))
            .to_vec(),
        ShapeKind::Rect { a, b, .. } if filled => vec![middle(Rect::around([*a, *b]))],
        ShapeKind::Rect { a, b, .. } => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)],
        ShapeKind::Polygon(rings) if filled => vec![middle(Rect::around(rings.iter().flatten().copied()))],
        ShapeKind::Polygon(rings) => rings.concat(),
    }
}
