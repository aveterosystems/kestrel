//! One pad in its area, and what a spoke there may measure.

use std::sync::Arc;

use ecad_model::{LayerId, NetId, Nm, Point, Rect, Track, Zone};
use ecad_rules::shape::{self, Area, Outline};
use ecad_rules::{Constraint, Item, ItemId};

use super::Starved;
use crate::route::{ends, widths};
use crate::world::World;

/// Widths are tried so far apart, from that of the area's own spokes down.
const NARROWER: Nm = 50_000;
/// So far from the pad copper of the area is looked for. What lies further away is not the copper round the pad.
pub(super) const REACH: Nm = 2_000_000;

pub(super) struct Site<'a> {
    pub world: &'a Arc<World>,
    pub id: ItemId,
    pub net: NetId,
    pub layer: LayerId,
    /// The copper of the pad.
    pub copper: Outline,
    /// The same grown to halfway across the gap, where there is nothing but spokes, and to its far side.
    pub halfway: Outline,
    pub beyond: Outline,
    pub middle: Point,
    /// The way its sides are turned on the board.
    pub angle: f64,
    /// How wide a spoke may be, the widest first.
    pub widths: Vec<Nm>,
    /// The filled copper of the area round the pad.
    filled: Vec<Area>,
}

impl<'a> Site<'a> {
    pub fn new(world: &'a Arc<World>, starved: &Starved) -> Option<Self> {
        let (board, layer) = (world.board(), starved.layer);
        let id = ItemId::Pad(starved.footprint, starved.pad);
        let Some(Item::Pad(footprint, pad)) = id.find(board) else {
            return None;
        };
        let zone = board.zones.get(starved.zone as usize)?;
        let pad = pad.on(layer);
        let middle = shape::pad_centre(&pad, &footprint.place);
        let (item, area) = (Item::Pad(footprint, &pad), Some(Item::Zone(zone, None)));
        let ask = |constraint| world.rules().ask(constraint, item, area, Some(layer));
        let spoke = ask(Constraint::SpokeWidth);
        let usual = spoke.opt.or(spoke.min).unwrap_or(zone.spoke_width);
        let widest = usual.min(pad.size.0).min(pad.size.1);
        let track = widths(world, pad.net, layer, middle);
        let least = track.least.max(zone.min_width);
        let widest = widest.min(track.most.unwrap_or(Nm::MAX));
        let steps = (0..).map(|n| widest - n * NARROWER).take_while(|&width| width > least);
        let copper = Outline::new(shape::pad(&pad, &footprint.place, 0));
        let gap = ask(Constraint::SpokeGap).least();
        Some(Self {
            halfway: copper.grown(gap / 2),
            beyond: copper.grown(gap),
            filled: filled(zone, layer, &copper.bounds.grown(REACH)),
            world,
            id,
            net: pad.net,
            layer,
            copper,
            middle,
            angle: pad.angle,
            widths: steps.chain((least <= widest).then_some(least)).collect(),
        })
    }

    /// Whether a new spoke of another pad begins in this one as well.
    pub fn has(&self, track: &Track) -> bool {
        let (start, _) = ends(track);
        track.net == self.net && track.layer == self.layer && self.copper.contains(start)
    }

    /// Whether the area has copper at a place.
    pub fn is_filled(&self, at: Point) -> bool {
        self.filled.iter().any(|piece| piece.contains(at))
    }
}

/// The filled pieces near a place that are joined to anything, with little of what lies further away.
fn filled(zone: &Zone, layer: LayerId, near: &Rect) -> Vec<Area> {
    let fills = zone.fills.iter().filter(|fill| fill.layer == layer && !fill.island);
    let pieces = fills.map(|fill| Area::new(vec![fill.outline.clone()]));
    let pieces = pieces.filter(|piece| piece.bounds().intersects(near));
    pieces.map(|piece| Area::new(piece.near(near))).collect()
}
