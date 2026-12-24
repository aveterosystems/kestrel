//! The copper of areas, which is worked out from the rest of the board.
//!
//! So filling areas again after an edit is no step of its own. Each state of the board keeps the areas as they were
//! filled for it, and going back or forward to it brings them along at once.

use std::sync::Arc;

use ecad_model::{Board, Footprint, Zone};

use crate::bounds::{around, reach};
use crate::change::Change;
use crate::item::Item;

/// The areas of a board, filled for just that state of it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Copper {
    zones: Arc<Vec<Arc<Zone>>>,
    /// Those with areas of their own, which are few.
    footprints: Vec<(u32, Arc<Footprint>)>,
}

impl Copper {
    pub fn of(board: &Board) -> Self {
        let footprints = (0..).zip(board.footprints.iter());
        let with_areas = footprints.filter(|(_, f)| !f.zones.is_empty());
        Self {
            zones: board.zones.clone(),
            footprints: with_areas.map(|(n, f)| (n, f.clone())).collect(),
        }
    }

    /// Puts it into the board when that is in the same state again.
    pub fn put_into(&self, board: &mut Board) {
        board.zones = self.zones.clone();
        for (n, footprint) in &self.footprints {
            if !Arc::ptr_eq(&board.footprints[*n as usize], footprint) {
                Arc::make_mut(&mut board.footprints)[*n as usize] = footprint.clone();
            }
        }
    }
}

/// The board as if its areas had never been filled.
pub(crate) fn without(board: &Board) -> Board {
    let mut empty = board.clone();
    let clear = |zone: &mut Arc<Zone>| {
        if !zone.fills.is_empty() {
            Arc::make_mut(zone).fills.clear();
        }
    };
    Arc::make_mut(&mut empty.zones).iter_mut().for_each(clear);
    for (n, _) in Copper::of(board).footprints {
        let footprint = Arc::make_mut(&mut Arc::make_mut(&mut empty.footprints)[n as usize]);
        footprint.zones.iter_mut().for_each(clear);
    }
    empty
}

/// The areas, and the footprints with areas, that are not the same in two boards that differ in nothing else.
pub(crate) fn refilled(old: &Board, new: &Board) -> Vec<Item> {
    fn other<'a, T>(old: &'a [Arc<T>], new: &'a [Arc<T>]) -> impl Iterator<Item = u32> + 'a {
        let pairs = (0..).zip(old.iter().zip(new));
        pairs.filter(|(_, (a, b))| !Arc::ptr_eq(a, b)).map(|(n, _)| n)
    }
    let zones = other(&old.zones, &new.zones).map(Item::Zone);
    zones
        .chain(other(&old.footprints, &new.footprints).map(Item::Footprint))
        .collect()
}

/// The change from one board to another that differs from it only in the copper of these areas.
pub(crate) fn change(board: &Board, refilled: Vec<Item>) -> Change {
    let place = around(refilled.iter().map(|&item| reach(board, item)));
    Change {
        refilled,
        before: place,
        after: place,
        ..Change::default()
    }
}
