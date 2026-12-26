//! Pads and vias. They are in the way as one thing for each look they have on some of their layers, and one for each
//! layer where machining left no more of them than a wider hole.

use ecad_model::{Board, Footprint, LayerSet, Machining, NetId, Pad, PadKind, PadShape, Point, Rect, Via};
use ecad_rules::ItemId;
use ecad_rules::shape::{self, Outline};

use super::thing::{Body, Kind, Thing, disc, lazy, solid};

/// What it looks like on some layers, and where a track to the middle of that is joined to it.
struct Look {
    rings: LayerSet,
    joins: LayerSet,
    copper: Outline,
}

/// What is the same on all layers.
struct Drilled<'a> {
    id: ItemId,
    net: NetId,
    /// Every layer that its copper or its hole is on.
    layers: LayerSet,
    /// The middle of the hole.
    at: Point,
    hole: Option<Outline>,
    machining: Option<&'a Machining>,
}

pub(super) fn via(board: &Board, id: ItemId, v: &Via) -> Vec<Thing> {
    let span: LayerSet = board.copper().filter(|l| (v.span.0..=v.span.1).contains(l)).collect();
    if v.others.is_empty() && v.machining.is_none() {
        let bounds = Rect::around([v.at]).grown(v.size.max(v.drill) / 2 + 1);
        return vec![lazy(id, v.net, span, v.pads, bounds)];
    }
    let drilled = Drilled {
        id,
        net: v.net,
        layers: span,
        at: v.at,
        hole: Some(disc(v.at, v.drill)),
        machining: v.machining.as_deref(),
    };
    let looks = v.sizes().map(|(layers, size)| Look {
        rings: LayerSet(layers.0 & v.pads.0),
        joins: v.pads,
        copper: disc(v.at, size),
    });
    drilled.things(board, looks.collect())
}

/// A slot without copper is milled like the edge, so it is there twice.
pub(super) fn pad(board: &Board, id: ItemId, f: &Footprint, p: &Pad) -> Vec<Thing> {
    let copper: LayerSet = board.copper().collect();
    let hole = shape::hole(p, &f.place).map(|hole| Outline::new(vec![hole]));
    let on = LayerSet(p.layers.0 & copper.0);
    let mut things = Vec::new();
    if let Some(slot) = hole.as_ref().filter(|_| is_slot(p)) {
        things.push(solid(id, Kind::Edge, NetId::NONE, copper, slot.clone()));
    }
    let drilled = Drilled {
        id,
        net: p.net,
        layers: if hole.is_some() { copper } else { on },
        at: f.place.apply(p.at),
        hole,
        machining: p.machining.as_deref(),
    };
    things.extend(drilled.things(board, looks(f, p, on)));
    things
}

fn looks(f: &Footprint, p: &Pad, on: LayerSet) -> Vec<Look> {
    let looks = p.looks(on).filter(|(_, look)| !is_bare(look));
    let looks: Vec<_> = looks
        .map(|(rings, look)| {
            let copper = Outline::new(shape::pad(&look, &f.place, 0));
            (rings, shape::pad_centre(&look, &f.place), copper)
        })
        .collect();
    // Without copper in its hole only its first side is joined to anything, as nothing links the two.
    let is_plated = p.kind == PadKind::Through;
    let first: LayerSet = on.iter().take(1).collect();
    let joins = |own: LayerSet, middle: Point| {
        let all = looks
            .iter()
            .filter(|(rings, _, copper)| *rings == own || copper.contains(middle));
        let all = all.fold(0, |all, (rings, ..)| all | rings.0);
        LayerSet(if is_plated { all } else { all & first.0 })
    };
    let joins: Vec<LayerSet> = looks.iter().map(|(rings, middle, _)| joins(*rings, *middle)).collect();
    let both = looks.into_iter().zip(joins);
    both.map(|((rings, _, copper), joins)| Look { rings, joins, copper })
        .collect()
}

impl Drilled<'_> {
    fn things(self, board: &Board, looks: Vec<Look>) -> Vec<Thing> {
        let milled = |layer| Some((layer, board.milled(self.machining, layer)?));
        let milled: Vec<_> = self.layers.iter().filter_map(milled).collect();
        let cut = milled.iter().fold(0, |all, (layer, _)| all | 1 << layer.0);
        let mut bare = LayerSet(self.layers.0 & !cut);
        let mut things = Vec::new();
        for Look { rings, joins, copper } in looks {
            let rings = LayerSet(rings.0 & !cut);
            if rings.0 != 0 {
                bare.0 &= !rings.0;
                let mut thing = self.thing(rings, copper);
                thing.joins.0 = joins.0 & !cut;
                things.push(thing);
            }
        }
        // On the layers that are left there is no more than the hole, which any of the looks can stand for.
        match things.first_mut() {
            _ if bare.0 == 0 => {}
            Some(first) => first.layers.0 |= bare.0,
            None => {
                let mut hole = self.thing(bare, Outline::default());
                (hole.rings, hole.joins) = Default::default();
                things.push(hole);
            }
        }
        things.extend(milled.into_iter().map(|(layer, width)| {
            let mut hole = self.thing([layer].into_iter().collect(), disc(self.at, width));
            (hole.joins, hole.is_cut) = (LayerSet::default(), true);
            hole
        }));
        things
    }

    fn thing(&self, layers: LayerSet, copper: Outline) -> Thing {
        let hole = self.hole.clone();
        Thing::new(self.id, Kind::Copper, self.net, layers, Body { copper, hole })
    }
}

fn is_slot(p: &Pad) -> bool {
    p.kind == PadKind::Unplated && p.drill.is_some_and(|(w, h)| w != h)
}

/// Whether an unplated hole is as large as its pad, so that no copper is left. Ported from
/// `PAD::FlashLayer` in KiCad's `pcbnew/pad.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
fn is_bare(p: &Pad) -> bool {
    let Some((w, h)) = p
        .drill
        .filter(|_| p.kind == PadKind::Unplated && p.offset == Point::ZERO)
    else {
        return false;
    };
    match p.shape {
        PadShape::Circle if w == h => w >= p.size.0,
        PadShape::Oval if w != h => w >= p.size.0 && h >= p.size.1,
        _ => false,
    }
}
