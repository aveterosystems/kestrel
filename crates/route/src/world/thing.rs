//! One thing to keep away from, and its exact outlines.

use std::sync::OnceLock;

use ecad_model::{Board, Footprint, LayerId, LayerKind, LayerSet, NetId, Point, Shape, Zone};
use ecad_rules::shape::{self, Core, Outline, Part};
use ecad_rules::{Item, ItemId, Rules};

use super::drilled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Copper with a net, a hole, or both.
    Copper,
    /// The edge of the board or a slot that is milled.
    Edge,
    /// A rule area that forbids tracks, vias or both.
    Area,
}

pub(crate) struct Thing {
    pub id: ItemId,
    pub kind: Kind,
    pub net: NetId,
    /// The copper layers where it is in the way.
    pub layers: LayerSet,
    /// Those where it has copper. On the others it is only a hole.
    pub rings: LayerSet,
    /// Where a track that leads to its middle is joined to it.
    pub joins: LayerSet,
    /// Whether machining left no more of a pad or via there than a wider hole, where nothing may lead to.
    pub is_cut: bool,
    pub bounds: ecad_model::Rect,
    body: OnceLock<Box<Body>>,
}

/// What a thing looks like.
#[derive(Default)]
pub(crate) struct Body {
    pub copper: Outline,
    pub hole: Option<Outline>,
}

impl Thing {
    pub(super) fn new(id: ItemId, kind: Kind, net: NetId, layers: LayerSet, body: Body) -> Self {
        let hole = body.hole.as_ref().map(|hole| hole.bounds);
        let bounds = hole.map_or(body.copper.bounds, |hole| hole.union(body.copper.bounds));
        Self {
            id,
            kind,
            net,
            layers,
            rings: layers,
            joins: layers,
            is_cut: false,
            bounds,
            body: OnceLock::from(Box::new(body)),
        }
    }

    /// Whether a track of a net is joined to it by touching it.
    pub fn is_copper_of(&self, net: NetId) -> bool {
        self.kind == Kind::Copper && self.net == net && !self.is_cut
    }

    /// Outlines of tracks and vias are only worked out where something comes near, as there are so many.
    pub fn body(&self, board: &Board) -> &Body {
        self.body.get_or_init(|| {
            Box::new(match self.id.find(board) {
                Some(Item::Track(t)) => Body {
                    copper: shape::track(t),
                    hole: None,
                },
                Some(Item::Via(v)) => {
                    // One that is not the same on all layers has its outlines already.
                    Body {
                        copper: disc(v.at, v.size),
                        hole: Some(disc(v.at, v.drill)),
                    }
                }
                _ => Body::default(),
            })
        })
    }
}

pub(super) fn all(rules: &Rules) -> Vec<Thing> {
    let board = rules.board();
    let copper: LayerSet = board.copper().collect();
    let mut things = Vec::with_capacity(board.tracks.len() + board.vias.len());
    for id in ItemId::all(board) {
        match id.find(board) {
            Some(Item::Track(t)) => things.push(lazy(id, t.net, one(t.layer), one(t.layer), bounds_of_track(t))),
            Some(Item::Via(v)) => things.extend(drilled::via(board, id, v)),
            Some(Item::Pad(f, p)) => things.extend(drilled::pad(board, id, f, p)),
            Some(Item::Shape(s, f)) => things.extend(drawing(rules, id, s, f, copper)),
            Some(item @ Item::Text(t, _)) if t.visible && copper.contains(t.layer) => {
                let outline = rules.outline(item, t.layer);
                things.push(solid(id, Kind::Copper, NetId::NONE, one(t.layer), outline));
            }
            Some(Item::Zone(z, _)) => things.extend(zone(id, z, copper)),
            _ => {}
        }
    }
    things.retain(|t| !t.bounds.is_empty() && t.layers.0 != 0);
    things
}

fn one(layer: LayerId) -> LayerSet {
    std::iter::once(layer).collect()
}

pub(super) fn disc(at: Point, across: i64) -> Outline {
    Outline::new(vec![Part::new(Core::Point(at), across as f64 / 2.0)])
}

pub(super) fn lazy(id: ItemId, net: NetId, layers: LayerSet, rings: LayerSet, bounds: ecad_model::Rect) -> Thing {
    Thing {
        id,
        kind: Kind::Copper,
        net,
        layers,
        rings,
        joins: rings,
        is_cut: false,
        bounds,
        body: OnceLock::new(),
    }
}

pub(super) fn solid(id: ItemId, kind: Kind, net: NetId, layers: LayerSet, copper: Outline) -> Thing {
    Thing::new(id, kind, net, layers, Body { copper, hole: None })
}

fn bounds_of_track(t: &ecad_model::Track) -> ecad_model::Rect {
    match t.shape {
        ecad_model::TrackShape::Line { start, end } => ecad_model::Rect::around([start, end]).grown(t.width / 2 + 1),
        ecad_model::TrackShape::Arc(_) => shape::track(t).bounds,
    }
}

/// Copper, or pieces of the edge, which each are a thing of their own as the whole board is inside them.
fn drawing(rules: &Rules, id: ItemId, s: &Shape, f: Option<&Footprint>, copper: LayerSet) -> Vec<Thing> {
    if copper.contains(s.layer) {
        let outline = rules.outline(Item::Shape(s, f), s.layer);
        return vec![solid(id, Kind::Copper, s.net, one(s.layer), outline)];
    }
    let kind = rules.board().layers.get(s.layer.0 as usize).map(|l| l.kind);
    if !matches!(kind, Some(LayerKind::Edge | LayerKind::Margin)) {
        return Vec::new();
    }
    let mut line = s.clone();
    if kind == Some(LayerKind::Edge) {
        // The mill runs along the middle of the line.
        line.width = 0;
    }
    let parts = shape::drawing(&line, &f.map(|f| f.place).unwrap_or_default());
    let piece = |part| solid(id, Kind::Edge, NetId::NONE, copper, Outline::new(vec![part]));
    parts.into_iter().map(piece).collect()
}

/// Other areas give way when they are filled again. A teardrop does not, as it is a part of its track.
fn zone(id: ItemId, z: &Zone, copper: LayerSet) -> Vec<Thing> {
    let layers = LayerSet(z.layers.0 & copper.0);
    if let Some(keepout) = z.keepout {
        if !(keepout.tracks || keepout.vias) {
            return Vec::new();
        }
        let area = Outline::new(vec![Part::area(z.outline.clone(), 0.0)]);
        return vec![solid(id, Kind::Area, NetId::NONE, layers, area)];
    }
    if !z.teardrop {
        return Vec::new();
    }
    let filled = layers
        .iter()
        .map(|l| solid(id, Kind::Copper, z.net, one(l), shape::of_zone_layer(z, l)));
    filled.collect()
}
