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
    /// Its shape, and on which layers. A hole has several: its rings, of which some may differ, and its
    /// plated wall on the layers without one.
    parts: Vec<(LayerSet, Copper)>,
    /// Every layer it has copper on.
    pub layers: LayerSet,
    /// Where touching it joins it.
    // shortcut: a pad with no plated hole joins on its first layer only, as in KiCad, since nothing
    // links its sides. Make an item of each side if copper on the other one has to join too.
    joins: LayerSet,
    /// Where machining left no more of it than a wider hole, which no zone joins.
    milled: LayerSet,
    pub bounds: Rect,
    /// Where lines of the ratsnest may end.
    pub anchors: Vec<Point>,
    /// Everything it shares a point of copper with, whatever the net.
    pub touching: Vec<Slot>,
    /// The pads that its part joins it to inside.
    pub inside: Vec<Slot>,
    /// Which cluster of its net it is in.
    pub cluster: u32,
    /// The end that leads nowhere.
    pub loose: Option<Point>,
    /// For a via, that it keeps its net whatever it touches. For a pad, that it takes any net, and so has no
    /// say in that of others.
    pub is_free: bool,
}

impl Item {
    /// `None` when there is no copper there. `copper` holds the board's copper layers.
    pub fn new(id: ItemId, board: &Board, copper: LayerSet) -> Option<Self> {
        match id {
            ItemId::Track(i) => Some(Self::track(id, board.tracks.get(i)?)),
            ItemId::Via(i) => {
                let via = board.vias.get(i)?;
                let mut item = Self::via(id, via);
                item.mill(via.machining.as_deref(), via.at, board);
                Some(item)
            }
            ItemId::Pad { footprint, pad } => {
                let footprint = board.footprints.get(footprint)?;
                let pad = footprint.pads.get(pad)?;
                let mut item = Self::pad(id, pad, &footprint.place, copper)?;
                item.is_free = board.is_free(pad);
                item.mill(pad.machining.as_deref(), footprint.place.apply(pad.at), board);
                Some(item)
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
            milled: LayerSet::default(),
            anchors,
            touching: Vec::new(),
            inside: Vec::new(),
            cluster: 0,
            loose: None,
            is_free: false,
        }
    }

    /// Something that may look different on some of its layers.
    fn with_parts(
        id: ItemId,
        net: NetId,
        parts: impl Iterator<Item = (LayerSet, Vec<Solid>)>,
        anchors: Vec<Point>,
    ) -> Self {
        let mut item = Self::with(id, net, LayerSet::default(), Copper::Solids(Vec::new()), anchors);
        item.parts.clear();
        parts
            .filter(|(layers, _)| layers.0 != 0)
            .for_each(|(layers, solids)| item.add(layers, solids));
        item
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
        let rings = via.sizes().map(|(layers, size)| {
            let ring = Solid::disc(via.at, size as f64 / 2.0);
            (LayerSet(layers.0 & via.pads.0), vec![ring])
        });
        let mut item = Self::with_parts(id, via.net, rings, vec![via.at]);
        item.is_free = via.free;
        let span: LayerSet = (via.span.0.0..=via.span.1.0).map(LayerId).collect();
        item.add_barrel(Solid::disc(via.at, via.drill as f64 / 2.0), span);
        item
    }

    fn pad(id: ItemId, pad: &Pad, place: &Placement, copper: LayerSet) -> Option<Self> {
        let layers = LayerSet(pad.layers.0 & copper.0);
        if layers == LayerSet::default() && pad.kind != PadKind::Through {
            return None;
        }
        let middle = solid::pad_centre(&pad.on(layers.iter().next().unwrap_or_default()), place);
        let looks = pad.looks(layers).map(|(layers, pad)| (layers, solid::pad(&pad, place)));
        let mut item = Self::with_parts(id, pad.net, looks, vec![middle]);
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

    /// Puts the hole that machining leaves in place of its copper, on the layers that it reaches.
    fn mill(&mut self, machining: Option<&Machining>, at: Point, board: &Board) {
        if machining.is_none() {
            return;
        }
        let joins = self.joins;
        for layer in self.layers.iter() {
            if let Some(width) = board.milled(machining, layer) {
                self.milled.insert(layer);
                self.parts.iter_mut().for_each(|(on, _)| on.0 &= !(1 << layer.0));
                self.add([layer].into_iter().collect(), vec![Solid::disc(at, width as f64 / 2.0)]);
            }
        }
        self.joins = joins;
    }

    /// `span` holds every layer the hole runs through.
    fn add_barrel(&mut self, wall: Solid, span: LayerSet) {
        let bare = LayerSet(span.0 & !self.layers.0);
        if bare != LayerSet::default() {
            self.add(bare, vec![wall]);
        }
    }

    fn add(&mut self, layers: LayerSet, solids: Vec<Solid>) {
        let copper = Copper::Solids(solids);
        self.bounds = self.bounds.union(copper.bounds());
        self.layers.0 |= layers.0;
        self.joins.0 |= layers.0;
        self.parts.push((layers, copper));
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
    pub fn is_fixed(&self) -> bool {
        self.is_pad() || self.is_fill() || self.is_free
    }

    /// Whether touching joins the two, as it does unless both hold on to nets of their own.
    pub fn may_join(&self, other: &Self) -> bool {
        // As in KiCad a track still joins what is left of a hole, which its checks then find.
        let milled = |fill: &Self, hole: &Self| if fill.is_fill() { hole.milled.0 } else { 0 };
        let on = self.joins.0 & other.joins.0 & !milled(self, other) & !milled(other, self);
        on != 0 && !self.keeps_apart(other)
    }

    /// Whether both hold on to nets of their own.
    pub fn keeps_apart(&self, other: &Self) -> bool {
        self.is_fixed() && other.is_fixed() && self.net != other.net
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

    /// Whether any of its copper is inside a shape, on whichever layer.
    pub fn has_copper_in(&self, shape: &Solid) -> bool {
        self.parts.iter().any(|(_, copper)| copper.touches_solid(shape))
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
