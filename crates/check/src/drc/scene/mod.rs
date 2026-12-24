//! The board as the checks see it: exact outlines, found by their place.
//!
//! - `index`: what is where on one layer
//! - `boundary`: the edge of the board
//! - `joints`: what copper joins an item to
//! - `openings`: where the solder mask leaves things bare
//! - `tiles`: squares of one layer, for checks of all copper together

mod boundary;
mod index;
mod joints;
mod openings;
mod tiles;

use std::collections::HashMap;
use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_model::{Board, LayerId, LayerKind, LayerSet, NetId, Nm, Pad, PadKind, PadShape, Point, Rect, Side, Zone};
use ecad_rules::shape::{self, Outline};
use ecad_rules::{Item, ItemId, Rules};
use rayon::prelude::*;

pub(super) use boundary::Boundary;
pub(super) use index::{Entry, Index};
pub(super) use openings::{has_no_copper, layer_of, openings};
pub(super) use tiles::Tile;

type OnLayers = Vec<(LayerId, Arc<Outline>)>;

pub(super) struct Scene<'a> {
    pub rules: &'a Rules,
    pub board: &'a Board,
    pub connected: &'a Connectivity,
    /// The items that checks have to look at: all, or those near a change.
    pub to_check: Vec<ItemId>,
    /// Everything but zones, by layer. Pads and vias with a hole are on every copper layer it goes
    /// through, with the hole alone where they have no copper.
    layers: Vec<Index>,
    /// What zones are filled with, by layer.
    fills: Vec<Index>,
    /// The holes of pads and vias.
    pub holes: Index,
    /// The courtyards of footprints, on the top and on the bottom.
    pub courtyards: [Index; 2],
    pub boundary: Boundary,
    /// The tracks, vias and pads of each net.
    nets: Vec<Vec<ItemId>>,
    /// Zones of copper, filled or not.
    pub zones: Vec<(ItemId, &'a Zone)>,
    /// Filled zones by their address, for the next scene.
    zone_outlines: ZoneOutlines,
}

/// Outlines of zones that need not be made again. The zone is kept so that its address stays its own.
pub(super) type ZoneOutlines = HashMap<usize, (Arc<Zone>, OnLayers)>;

impl<'a> Scene<'a> {
    /// `zones` are those of an earlier scene, or none.
    pub fn new(rules: &'a Rules, connected: &'a Connectivity, zones: &ZoneOutlines) -> Self {
        let board = rules.board();
        let ids: Vec<ItemId> = ItemId::all(board).collect();
        let on_layers = ids.par_iter().map(|&id| (id, outlines(rules, id))).collect::<Vec<_>>();
        let mut layers: Vec<Vec<Entry>> = board.layers.iter().map(|_| Vec::new()).collect();
        for (id, outlines) in on_layers {
            for (layer, outline) in outlines {
                layers[layer.0 as usize].push(Entry { id, outline });
            }
        }
        let zone_outlines = zone_outlines(board, &ids, zones);
        let mut zones = Vec::new();
        let mut fills: Vec<Vec<Entry>> = board.layers.iter().map(|_| Vec::new()).collect();
        for &id in &ids {
            let Some(zone) = zone_of(board, id) else { continue };
            if Item::Zone(zone, None).has_copper(board) {
                zones.push((id, &**zone));
            }
            for (layer, outline) in &zone_outlines[&(Arc::as_ptr(zone) as usize)].1 {
                let outline = outline.clone();
                fills[layer.0 as usize].push(Entry { id, outline });
            }
        }
        let holes = ids
            .par_iter()
            .filter_map(|&id| hole_of(id.find(board)?).map(|outline| Entry { id, outline }));
        let holes = Index::new(holes.collect());
        let courtyards = [Side::Top, Side::Bottom].map(|side| Index::new(courtyards(rules, side)));
        Self {
            rules,
            board,
            connected,
            layers: layers.into_par_iter().map(Index::new).collect(),
            fills: fills.into_par_iter().map(Index::new).collect(),
            holes,
            courtyards,
            boundary: Boundary::new(board, &ids),
            nets: nets(board, &ids),
            zones,
            zone_outlines,
            to_check: ids,
        }
    }

    pub fn into_zone_outlines(self) -> ZoneOutlines {
        self.zone_outlines
    }

    pub fn item(&self, id: ItemId) -> Option<Item<'a>> {
        id.find(self.board)
    }

    /// Everything but zones.
    pub fn layer(&self, layer: LayerId) -> &Index {
        &self.layers[layer.0 as usize]
    }

    /// The same for a layer that may not be in the board's list.
    pub fn known_layer(&self, layer: LayerId) -> Option<&Index> {
        self.layers.get(layer.0 as usize)
    }

    /// What zones are filled with.
    pub fn fills(&self, layer: LayerId) -> &Index {
        &self.fills[layer.0 as usize]
    }

    /// The tracks, vias and pads of a net.
    pub fn net(&self, net: NetId) -> impl Iterator<Item = (ItemId, Item<'a>)> {
        let ids = self.nets.get(net.0 as usize).into_iter().flatten();
        ids.filter_map(|&id| Some((id, self.item(id)?)))
    }

    pub fn copper(&self) -> LayerSet {
        self.board.copper().collect()
    }

    pub fn kind(&self, layer: LayerId) -> Option<LayerKind> {
        self.board.layers.get(layer.0 as usize).map(|l| l.kind)
    }

    /// The copper layers an item is on. Holes go through all layers of a pad.
    pub fn copper_layers(&self, item: Item) -> LayerSet {
        match item {
            Item::Pad(_, p) if p.drill.is_some() => self.copper(),
            _ => LayerSet(item.layers(self.board).0 & self.copper().0),
        }
    }

    /// All items with something within `reach` of a box, on whatever layer.
    pub fn near(&self, place: &Rect, reach: Nm) -> Vec<ItemId> {
        let others = [&self.holes, &self.courtyards[0], &self.courtyards[1]];
        let all = self.layers.iter().chain(&self.fills).chain(others);
        let near = all.flat_map(|index| index.near(place, reach)).map(|entry| entry.id);
        let place = place.grown(reach);
        let zones = self.zones.iter().filter(|(_, zone)| {
            let bounds = Rect::around(zone.outline.iter().flatten().copied());
            bounds.intersects(&place)
        });
        near.chain(zones.map(|(id, _)| *id)).collect()
    }

    pub fn net_name(&self, net: NetId) -> &str {
        self.board.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }
}

/// The boxes round an item, with the layers they are for. Zones have none, as they are large.
pub(super) fn bounds(rules: &Rules, id: ItemId) -> Vec<(LayerSet, Rect)> {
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

fn nets(board: &Board, ids: &[ItemId]) -> Vec<Vec<ItemId>> {
    let mut nets = vec![Vec::new(); board.nets.len()];
    for &id in ids {
        let net = match id.find(board) {
            Some(item @ (Item::Track(_) | Item::Via(_) | Item::Pad(..))) => item.net(board),
            _ => None,
        };
        if let Some(members) = net.and_then(|net| nets.get_mut(net.0 as usize)) {
            members.push(id);
        }
    }
    nets
}

fn zone_of(board: &Board, id: ItemId) -> Option<&Arc<Zone>> {
    match id {
        ItemId::Zone(n) => board.zones.get(n as usize),
        ItemId::FootprintZone(f, n) => board.footprints.get(f as usize)?.zones.get(n as usize),
        _ => None,
    }
    .filter(|z| z.keepout.is_none())
}

fn zone_outlines(board: &Board, ids: &[ItemId], known: &ZoneOutlines) -> ZoneOutlines {
    let zones: Vec<&Arc<Zone>> = ids.iter().filter_map(|&id| zone_of(board, id)).collect();
    let outlines = |zone: &Arc<Zone>| {
        let layers = zone.layers.iter().filter(|l| (l.0 as usize) < board.layers.len());
        let filled = layers.map(|l| (l, Arc::new(shape::of_zone_layer(zone, l))));
        filled.filter(|(_, o)| !o.is_empty()).collect::<OnLayers>()
    };
    let each = zones.into_par_iter().map(|zone| {
        let address = Arc::as_ptr(zone) as usize;
        let outlines = known
            .get(&address)
            .map_or_else(|| outlines(zone), |(_, known)| known.clone());
        (address, (zone.clone(), outlines))
    });
    each.collect()
}

/// What an item looks like on each layer that some check looks at.
fn outlines(rules: &Rules, id: ItemId) -> OnLayers {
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
        Item::Pad(f, p) => {
            let copper: LayerSet = board.copper().collect();
            let ring = Arc::new(Outline::new(shape::pad(p, &f.place, 0)));
            let hole = shape::hole(p, &f.place).map(|h| Arc::new(Outline::new(vec![h])));
            let all = if hole.is_some() {
                LayerSet(p.layers.0 | copper.0)
            } else {
                p.layers
            };
            let kind = |l: LayerId| board.layers.get(l.0 as usize).map(|l| l.kind);
            let on = |l: LayerId| match is_flashed(p, l, copper) {
                true if kind(l) == Some(LayerKind::Mask) => {
                    let margin = openings::margin(rules, item, l);
                    Some((l, Arc::new(Outline::new(shape::pad(p, &f.place, margin)))))
                }
                true => Some((l, ring.clone())),
                false => Some((l, hole.clone()?)),
            };
            all.iter().filter(is_checked).filter_map(on).collect()
        }
        Item::Via(v) => {
            let copper = item.layers(board).iter().map(|l| (l, Arc::new(shape::via(v, l))));
            let opening = |l| {
                let radius = v.size as f64 / 2.0 + openings::margin(rules, item, l) as f64;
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

fn courtyards(rules: &Rules, side: Side) -> Vec<Entry> {
    let footprints = rules.board().footprints.iter().enumerate();
    let on_side = footprints.filter_map(|(n, f)| {
        let outline = rules.courtyards(f).on(side)?.clone();
        Some(Entry {
            id: ItemId::Footprint(n as u32),
            outline: Arc::new(outline),
        })
    });
    on_side.collect()
}

pub(super) fn hole_of(item: Item) -> Option<Arc<Outline>> {
    let hole = match item {
        Item::Pad(f, p) => shape::hole(p, &f.place)?,
        Item::Via(v) => shape::Part::new(shape::Core::Point(v.at), v.drill as f64 / 2.0),
        _ => return None,
    };
    Some(Arc::new(Outline::new(vec![hole])))
}

/// Whether a pad has copper, or an opening, on a layer. An unplated hole that is as large as its pad
/// leaves none. Ported from `PAD::FlashLayer` in KiCad's `pcbnew/pad.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
pub(super) fn is_flashed(pad: &Pad, layer: LayerId, copper: LayerSet) -> bool {
    if !pad.layers.contains(layer) {
        return false;
    }
    if pad.kind != PadKind::Unplated || !copper.contains(layer) || pad.offset != Point::ZERO {
        return true;
    }
    let Some((w, h)) = pad.drill else { return true };
    match pad.shape {
        PadShape::Circle if w == h => w < pad.size.0,
        PadShape::Oval if w != h => w < pad.size.0 || h < pad.size.1,
        _ => true,
    }
}
