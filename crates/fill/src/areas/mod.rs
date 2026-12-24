//! The areas of a board, which of them goes first, and how far each may reach.
//!
//! - `extent`: an area's outline after smoothing, within the board

mod extent;

pub(crate) use extent::extent;

use ecad_model::{Board, Footprint, LayerId, NetId, Point, Rect, Zone, ZoneFill};
use ecad_rules::{Item, ItemId};

use crate::outline::Ring;
use crate::region::{Corner, Locator, Region, turned_out};

/// An area made ready to be filled, or to keep copper out.
pub(crate) struct Area<'a> {
    pub id: ItemId,
    pub zone: &'a Zone,
    /// Without its old copper, and with copper in its whole outline: how rules may see it that go by places.
    unfilled_and_full: Option<Box<[Zone; 2]>>,
    footprint: Option<&'a Footprint>,
    pub outline: Region,
    pub bounds: Rect,
    inside: Locator,
    /// Its place among all areas, for those that nothing else tells apart.
    order: usize,
}

impl<'a> Area<'a> {
    fn new(id: ItemId, zone: &'a Zone, footprint: Option<&'a Footprint>, order: usize, by_place: bool) -> Self {
        let turned = |rings: &[Ring]| turned_out(rings.iter().cloned());
        let (outside, holes) = zone.outline.split_at(zone.outline.len().min(1));
        let outline = Region::union(&turned(outside)).without(&turned(holes));
        Self {
            id,
            zone,
            unfilled_and_full: by_place.then(|| Box::new(unfilled_and_full(zone))),
            footprint,
            bounds: outline.bounds(),
            inside: Locator::new(&outline.rings),
            outline,
            order,
        }
    }

    /// As the design rules know it before it has copper.
    pub fn item(&self) -> Item<'_> {
        let unfilled = self.unfilled_and_full.as_ref().map(|both| &both[0]);
        Item::Zone(unfilled.unwrap_or(self.zone), self.footprint)
    }

    /// As if its copper went as far as it can, if that may make a difference to the rules.
    pub fn item_when_full(&self) -> Option<Item<'_>> {
        let both = self.unfilled_and_full.as_ref()?;
        Some(Item::Zone(&both[1], self.footprint))
    }

    pub fn is_filled(&self) -> bool {
        self.zone.keepout.is_none() && !self.outline.is_empty()
    }

    pub fn keeps_copper_out(&self, layer: LayerId) -> bool {
        self.zone.keepout.is_some_and(|k| k.copper) && self.zone.layers.contains(layer)
    }

    /// Whether this one is filled first, and the other gives way.
    pub fn goes_before(&self, other: &Area) -> bool {
        self.rank() > other.rank()
    }

    /// The highest goes first.
    ///
    /// Ported from `ZONE::HigherPriority` in KiCad's `pcbnew/zone.cpp`.
    pub fn rank(&self) -> (bool, u32, u128, usize) {
        (self.zone.teardrop, self.zone.priority, self.zone.uuid, self.order)
    }

    pub fn has_net_of(&self, other: &Area) -> bool {
        self.zone.net == other.zone.net
    }

    /// Whether copper of the same net may run into this one. Without a net it keeps to itself.
    pub fn joins(&self, net: NetId) -> bool {
        self.zone.net == net && (self.zone.teardrop || net != NetId::NONE)
    }

    /// Whether the outlines overlap or share a side.
    fn meets(&self, other: &Area) -> bool {
        self.bounds.grown(1).intersects(&other.bounds)
            && !self.outline.grown(1, Corner::Cut, 1).within(&other.outline).is_empty()
    }
}

fn unfilled_and_full(zone: &Zone) -> [Zone; 2] {
    let pieces = zone.layers.iter().flat_map(|layer| {
        zone.outline.first().map(|outline| ZoneFill {
            layer,
            outline: outline.clone(),
            island: false,
        })
    });
    let with = |fills| Zone { fills, ..zone.clone() };
    [with(vec![]), with(pieces.collect())]
}

/// Every area of a board, those in footprints too.
pub(crate) struct Areas<'a> {
    pub list: Vec<Area<'a>>,
}

impl<'a> Areas<'a> {
    /// With `by_place` when the project has rules of its own, which can go by what an area reaches into.
    pub fn new(board: &'a Board, by_place: bool) -> Self {
        let areas = ItemId::all(board).filter_map(|id| match id.find(board)? {
            Item::Zone(zone, footprint) => Some((id, zone, footprint)),
            _ => None,
        });
        let areas = areas.enumerate();
        Self {
            list: areas
                .map(|(n, (id, zone, footprint))| Area::new(id, zone, footprint, n, by_place))
                .collect(),
        }
    }

    /// The other areas with something on a layer near `bounds`.
    pub fn others(&self, area: &Area, layer: LayerId, bounds: Rect) -> impl Iterator<Item = &Area<'a>> {
        let id = area.id;
        let on_layer = self.list.iter().filter(move |o| o.zone.layers.contains(layer));
        on_layer.filter(move |o| o.id != id && o.bounds.intersects(&bounds))
    }

    /// Whether a hole that has lost its ring on a layer gets it back, because it stands in an area
    /// of its own net.
    ///
    /// Ported from the first pass over vias and pads in `ZONE_FILLER::Fill` in KiCad's `pcbnew/zone_filler.cpp`.
    /// Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
    /// GPL-3.0-or-later.
    pub fn restores_ring(&self, net: NetId, at: Point, reach: f64, layer: LayerId) -> bool {
        let here = |a: &&Area| a.zone.layers.contains(layer) && a.inside.touches(at, reach);
        let on_board = || self.list.iter().filter(|a| a.footprint.is_none()).filter(here);
        if on_board().any(|a| a.keeps_copper_out(layer)) {
            return false;
        }
        let rank = |a: &&Area| (a.zone.priority, a.zone.net == net);
        let first = on_board().filter(|a| a.is_filled()).max_by_key(rank);
        first.is_some_and(|a| a.zone.net == net)
    }
}
