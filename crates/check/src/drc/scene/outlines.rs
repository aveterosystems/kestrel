//! What an item looks like on each layer.

use std::sync::Arc;

use ecad_model::{Footprint, LayerId, LayerKind, LayerSet, Nm, Pad, PadKind, PadShape, Point, Rect};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Item, ItemId, Rules};

use super::openings;

pub(super) type OnLayers = Vec<(LayerId, Arc<Outline>)>;

/// On every layer that some check looks at.
pub(super) fn outlines(rules: &Rules, id: ItemId) -> OnLayers {
    let board = rules.board();
    let Some(item) = id.find(board) else {
        return Vec::new();
    };
    let is_checked = |l: &LayerId| {
        let kind = board.layers.get(l.0 as usize).map(|l| l.kind);
        kind.is_some_and(|k| !matches!(k, LayerKind::User))
    };
    match item {
        Item::Zone(..) | Item::Footprint(_) => Vec::new(),
        Item::Text(t, _) if !t.visible => Vec::new(),
        Item::Pad(f, p) => of_pad(rules, f, p).into_iter().filter(|(l, _)| is_checked(l)).collect(),
        Item::Via(v) => {
            let copper = item.layers(board).iter().map(|l| (l, Arc::new(rules.outline(item, l))));
            let opening = |l| {
                let radius = v.size_on(l) as f64 / 2.0 + openings::margin(rules, item, l) as f64;
                let ring = shape::Part::new(shape::Core::Point(v.at), radius);
                (l, Arc::new(Outline::new(vec![ring])))
            };
            let openings = openings::openings(rules, v).map(opening);
            copper.chain(openings).collect()
        }
        _ => {
            let layers = item.layers(board).iter().filter(is_checked);
            layers.map(|l| (l, Arc::new(rules.outline(item, l)))).collect()
        }
    }
}

/// The ring, the opening or the hole alone, whatever there is on each layer.
fn of_pad(rules: &Rules, footprint: &Footprint, pad: &Pad) -> OnLayers {
    let board = rules.board();
    let item = Item::Pad(footprint, pad);
    let copper: LayerSet = board.copper().collect();
    let ring_on = |l| Arc::new(Outline::new(shape::pad(&pad.on(l), &footprint.place, 0)));
    // Most pads are the same everywhere, so their outline is made once and shared.
    let usual = ring_on(board.copper().next().unwrap_or(LayerId(0)));
    let hole = shape::hole(pad, &footprint.place).map(|h| Arc::new(Outline::new(vec![h])));
    let drilled = if hole.is_some() { copper.0 } else { 0 };
    let is_mask = |l: LayerId| {
        let layer = board.layers.get(l.0 as usize);
        layer.is_some_and(|l| l.kind == LayerKind::Mask)
    };
    let on = |l: LayerId| match is_flashed(pad, l, copper) {
        _ if copper.contains(l) && board.milled(pad.machining.as_deref(), l).is_some() => {
            Some((l, Arc::new(rules.outline(item, l))))
        }
        true if is_mask(l) => {
            let margin = openings::margin(rules, item, l);
            let opening = shape::pad(&pad.on(l), &footprint.place, margin);
            Some((l, Arc::new(Outline::new(opening))))
        }
        true if pad.others.is_empty() => Some((l, usual.clone())),
        true => Some((l, ring_on(l))),
        false => Some((l, hole.clone()?)),
    };
    LayerSet(pad.layers.0 | drilled).iter().filter_map(on).collect()
}

/// The boxes round an item, with the layers they are for. Zones have none, as they are large.
pub(in crate::drc) fn bounds(rules: &Rules, id: ItemId) -> Vec<(LayerSet, Rect)> {
    let board = rules.board();
    let on_layers = outlines(rules, id).into_iter();
    let mut boxes: Vec<(LayerSet, Rect)> = on_layers
        .map(|(layer, outline)| (std::iter::once(layer).collect(), outline.bounds))
        .collect();
    let item = id.find(board);
    boxes.extend(
        item.and_then(hole_of)
            .map(|hole| (board.copper().collect(), hole.bounds)),
    );
    if let Some(Item::Footprint(footprint)) = item {
        let courtyards = rules.courtyards(footprint);
        let sides = [&courtyards.top, &courtyards.bottom].into_iter().flatten();
        boxes.extend(sides.map(|side| (LayerSet::default(), side.bounds)));
    }
    boxes
}

pub(in crate::drc) fn hole_of(item: Item) -> Option<Arc<Outline>> {
    let hole = match item {
        Item::Pad(f, p) => shape::hole(p, &f.place)?,
        Item::Via(v) => shape::Part::new(shape::Core::Point(v.at), v.drill as f64 / 2.0),
        _ => return None,
    };
    Some(Arc::new(Outline::new(vec![hole])))
}

/// How far a hole reaches beyond the copper of its own pad or via, as it does where a file has the two mixed up.
pub(super) fn overhang(item: Item) -> Nm {
    let Some(hole) = hole_of(item) else { return 0 };
    let beyond = |copper: Rect| {
        let (min, max) = (copper.min - hole.bounds.min, hole.bounds.max - copper.max);
        min.x.max(min.y).max(max.x).max(max.y).max(0)
    };
    match item {
        Item::Pad(f, p) => {
            let looks = p.looks(p.layers);
            let copper = looks.map(|(_, pad)| Outline::new(shape::pad(&pad, &f.place, 0)).bounds);
            copper.map(beyond).max().unwrap_or(0)
        }
        Item::Via(v) => (v.drill - v.sizes().map(|(_, size)| size).min().unwrap_or(v.size)).max(0) / 2,
        _ => 0,
    }
}

/// Whether a pad has copper, or an opening, on a layer. An unplated hole that is as large as its pad
/// leaves none. Ported from `PAD::FlashLayer` in KiCad's `pcbnew/pad.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
pub(in crate::drc) fn is_flashed(pad: &Pad, layer: LayerId, copper: LayerSet) -> bool {
    if !pad.layers.contains(layer) {
        return false;
    }
    if pad.kind != PadKind::Unplated || !copper.contains(layer) || pad.on(layer).offset != Point::ZERO {
        return true;
    }
    let Some((w, h)) = pad.drill else { return true };
    let pad = pad.on(layer);
    match pad.shape {
        PadShape::Circle if w == h => w < pad.size.0,
        PadShape::Oval if w != h => w < pad.size.0 || h < pad.size.1,
        _ => true,
    }
}
