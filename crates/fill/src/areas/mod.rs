//! The areas of a board, which of them goes first, and how far each may reach.
//!
//! - `extent`: an area's outline after smoothing, within the board

mod extent;
#[cfg(test)]
mod tests;

pub(crate) use extent::extent;

use std::borrow::Cow;

use ecad_model::{Board, LayerId, NetId, Point, Rect, Zone};

use crate::outline::Ring;
use crate::region::{Corner, Locator, Region, turned_out};
use crate::settings::{AreaId, Pour, Settings};

/// An area made ready to be filled, or to keep copper out.
pub(crate) struct Area<'a> {
    pub id: AreaId,
    pub zone: &'a Zone,
    pub pour: Cow<'a, Pour>,
    pub outline: Region,
    pub bounds: Rect,
    inside: Locator,
    /// Its place among all areas, for those of the same priority.
    order: usize,
}

impl<'a> Area<'a> {
    fn new(id: AreaId, zone: &'a Zone, settings: &'a Settings, order: usize) -> Self {
        let turned = |rings: &[Ring]| turned_out(rings.iter().cloned());
        let (outside, holes) = zone.outline.split_at(zone.outline.len().min(1));
        let outline = Region::union(&turned(outside)).without(&turned(holes));
        Self {
            id,
            zone,
            pour: settings.pours.get(&id).map_or_else(Default::default, Cow::Borrowed),
            bounds: outline.bounds(),
            inside: Locator::new(&outline.rings),
            outline,
            order,
        }
    }

    pub fn is_filled(&self) -> bool {
        self.zone.keepout.is_none() && !self.outline.is_empty()
    }

    pub fn keeps_copper_out(&self, layer: LayerId) -> bool {
        self.zone.keepout.is_some_and(|k| k.copper) && self.zone.layers.contains(layer)
    }

    /// Whether this one is filled first, and the other gives way.
    ///
    /// shortcut: KiCad lets the greater UUID win between equal priorities, and the model has no
    /// UUID for an area, so the later one in the file wins; compare them once the model has them.
    pub fn goes_before(&self, other: &Area) -> bool {
        self.rank() > other.rank()
    }

    /// The highest goes first.
    pub fn rank(&self) -> (bool, u32, usize) {
        (self.zone.teardrop, self.zone.priority, self.order)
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

/// Every area of a board, those in footprints too.
pub(crate) struct Areas<'a> {
    pub list: Vec<Area<'a>>,
}

impl<'a> Areas<'a> {
    pub fn new(board: &'a Board, settings: &'a Settings) -> Self {
        let on_board = board.zones.iter().enumerate();
        let on_board = on_board.map(|(n, zone)| (AreaId::on_board(n), &**zone));
        let in_footprints = board.footprints.iter().enumerate().flat_map(|(f, footprint)| {
            footprint.zones.iter().enumerate().map(move |(n, zone)| {
                let id = AreaId {
                    footprint: Some(f as u32),
                    index: n as u32,
                };
                (id, &**zone)
            })
        });
        let all = on_board.chain(in_footprints).enumerate();
        Self {
            list: all
                .map(|(order, (id, zone))| Area::new(id, zone, settings, order))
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
    /// Ported from the first pass over vias and pads in `ZONE_FILLER::Fill`.
    pub fn restores_ring(&self, net: NetId, at: Point, reach: f64, layer: LayerId) -> bool {
        let here = |a: &&Area| a.zone.layers.contains(layer) && a.inside.touches(at, reach);
        let on_board = || self.list.iter().filter(|a| a.id.footprint.is_none()).filter(here);
        if on_board().any(|a| a.keeps_copper_out(layer)) {
            return false;
        }
        let rank = |a: &&Area| (a.zone.priority, a.zone.net == net);
        let first = on_board().filter(|a| a.is_filled()).max_by_key(rank);
        first.is_some_and(|a| a.zone.net == net)
    }
}
