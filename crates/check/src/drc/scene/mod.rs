//! The board as the checks see it: exact outlines, found by their place.
//!
//! - `index`: what is where on one layer
//! - `boundary`: the edge of the board
//! - `joints`: what copper joins an item to
//! - `openings`: where the solder mask leaves things bare
//! - `outlines`: what an item looks like on each layer
//! - `tiles`: squares of one layer, for checks of all copper together

mod boundary;
mod index;
mod joints;
mod openings;
mod outlines;
mod tiles;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use ecad_connect::Connectivity;
use ecad_model::{Board, LayerId, LayerKind, LayerSet, NetId, Nm, Rect, Side, Zone};
use ecad_rules::shape;
use ecad_rules::{Item, ItemId, Rules};
use rayon::prelude::*;

pub(super) use boundary::Boundary;
pub(super) use index::{Entry, Index};
pub(super) use openings::{has_no_copper, layer_of, openings};
pub(super) use outlines::{bounds, hole_of, is_flashed};
pub(super) use tiles::Tile;

use outlines::{OnLayers, outlines, overhang};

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
    /// The furthest that any hole reaches beyond its own copper. Whoever looks for holes near copper by the
    /// outlines of copper has to look this much further.
    pub overhang: Nm,
    /// The courtyards of footprints, on the top and on the bottom.
    pub courtyards: [Index; 2],
    pub boundary: Boundary,
    /// The tracks, vias and pads of each net.
    nets: Vec<Vec<ItemId>>,
    /// Zones of copper, filled or not.
    pub zones: Vec<(ItemId, &'a Zone)>,
    /// Filled zones by their address, for the next scene.
    zone_outlines: ZoneOutlines,
    /// What the checks of return paths and crosstalk share.
    pub signals: OnceLock<super::signals::Shared>,
    /// Cross-sections the crosstalk check solved, kept from one check to the next.
    pub cuts: Arc<super::signals::Cuts>,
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
        let overhang = ids.par_iter().filter_map(|id| Some(overhang(id.find(board)?)));
        let overhang = overhang.max().unwrap_or(0);
        let courtyards = [Side::Top, Side::Bottom].map(|side| Index::new(courtyards(rules, side)));
        Self {
            rules,
            board,
            connected,
            layers: layers.into_par_iter().map(Index::new).collect(),
            fills: fills.into_par_iter().map(Index::new).collect(),
            holes,
            overhang,
            courtyards,
            boundary: Boundary::new(board, &ids),
            nets: nets(board, &ids),
            zones,
            zone_outlines,
            signals: OnceLock::new(),
            cuts: Arc::default(),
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
