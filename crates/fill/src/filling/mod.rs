//! Filling every area of a board, or only those that an edit has touched.
//!
//! Each layer of each area is poured on its own, so they are poured side by side. Then areas give
//! way to those that go before them, and only then can it be told which copper stands alone.
//!
//! - `steps`: the order of the work
//! - `waves`: which areas can give way at the same time
//! - `wiring`: what tracks, vias and pads join
//! - `islands`: copper that no pad reaches
//! - `settling`: removing islands, and using the room that leaves
//! - `reuse`: what is still good from the fill before
//! - `strays`: old copper that new copper could come too close to

mod islands;
mod reuse;
mod settling;
mod steps;
mod strays;
mod waves;
mod wiring;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::{Board, LayerId, ZoneFill};
use ecad_rules::{Change, Item, ItemId, Rules};

use crate::control::Control;
use crate::region::{Piece, Region, cut_open};
use settling::Second;

/// One layer of one area.
pub(crate) type PartId = (ItemId, LayerId);

/// The copper of a board's areas, and what the next fill can use again.
#[derive(Clone)]
pub struct Filled {
    parts: HashMap<PartId, Kept>,
    /// Those of the board that was filled.
    rules: Arc<Rules>,
}

#[derive(Clone, Debug)]
struct Kept {
    /// Before giving way to other areas.
    poured: Arc<Region>,
    /// Before islands were removed.
    first: Arc<Region>,
    /// After giving way again, where an island had gone.
    second: Option<Second>,
    pieces: Arc<Vec<Island>>,
}

/// A piece of copper, and whether it is joined to nothing.
#[derive(Clone, Debug, PartialEq)]
struct Island {
    piece: Piece,
    alone: bool,
}

/// Fills every area of the board that the rules are of. `None` when it was stopped.
pub fn fill(rules: Rules, control: &Control) -> Option<Filled> {
    steps::run(Arc::new(rules), None, control)
}

/// Fills again after an edit, by the same rules, keeping what the edit cannot have touched. The
/// copper is just what [`fill`] would give.
pub fn refill(previous: &Filled, board: &Board, control: &Control) -> Option<Filled> {
    let rules = previous.rules.after(board);
    let change = Change::between(previous.board(), board);
    let change = change.filter(|change| !rules.depend_on_ways() && !change.counts_elsewhere(&previous.rules, &rules));
    let kept = change.as_ref().map(|change| (previous, change));
    steps::run(Arc::new(rules), kept, control)
}

impl Filled {
    /// The board that this is the copper of. Its own areas may hold other copper.
    pub fn board(&self) -> &Board {
        self.rules.board()
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// The copper of an area as the board model holds it, layer by layer.
    pub fn fills(&self, area: ItemId) -> Vec<ZoneFill> {
        let mut parts: Vec<_> = self.parts.iter().filter(|(id, _)| id.0 == area).collect();
        parts.sort_by_key(|(id, _)| id.1);
        let fills = parts.into_iter().flat_map(|(&(_, layer), kept)| {
            kept.pieces.iter().map(move |island| ZoneFill {
                layer,
                outline: cut_open(&island.piece),
                island: island.alone,
            })
        });
        fills.collect()
    }

    /// Every area that has been filled, in the order of the board.
    pub fn areas(&self) -> Vec<ItemId> {
        let areas: BTreeSet<ItemId> = self.parts.keys().map(|(id, _)| *id).collect();
        areas.into_iter().collect()
    }

    /// The areas of `board`, which is the one this is the copper of, that need it. `had` is the board of `before`
    /// with the copper its areas really had then. The areas that still have that copper, and would get what they
    /// would have got then, may keep it: it can be from another program and differ a little from ours.
    pub fn needed(&self, before: &Self, had: &Board, board: &Board) -> Vec<ItemId> {
        let Some(change) = Change::between(had, board) else {
            return self.areas();
        };
        let olds = before.areas().into_iter();
        let was: HashMap<ItemId, ItemId> = olds.filter_map(|old| Some((change.now(old)?, old))).collect();
        let keeps = |id: ItemId| {
            let Some(&old) = was.get(&id) else { return false };
            let has_same = match (old.find(had), id.find(board)) {
                (Some(Item::Zone(old, _)), Some(Item::Zone(new, _))) => {
                    std::ptr::eq(old, new) || old.fills == new.fills
                }
                _ => false,
            };
            has_same && self.pieces(id) == before.pieces(old)
        };
        self.areas().into_iter().filter(|&id| !keeps(id)).collect()
    }

    fn pieces(&self, area: ItemId) -> BTreeMap<LayerId, &Vec<Island>> {
        let parts = self.parts.iter().filter(|(id, _)| id.0 == area);
        parts.map(|(id, kept)| (id.1, &*kept.pieces)).collect()
    }

    /// Puts the copper of some areas into a board that is the one it was made for.
    pub fn put_into(&self, board: &mut Board, areas: &[ItemId]) {
        for &id in areas {
            put(board, id, self.fills(id));
        }
    }
}

/// Leaves everything alone that already has just this copper.
fn put(board: &mut Board, id: ItemId, fills: Vec<ZoneFill>) {
    match id.find(board) {
        Some(Item::Zone(zone, _)) if zone.fills != fills => {}
        _ => return,
    }
    let zone = match id {
        ItemId::Zone(n) => Arc::make_mut(&mut board.zones).get_mut(n as usize),
        ItemId::FootprintZone(f, n) => {
            let footprint = Arc::make_mut(&mut board.footprints).get_mut(f as usize);
            footprint.and_then(|f| Arc::make_mut(f).zones.get_mut(n as usize))
        }
        _ => None,
    };
    if let Some(zone) = zone {
        Arc::make_mut(zone).fills = fills;
    }
}
