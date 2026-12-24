//! Working out new copper, away from the interface.

use std::{collections::BTreeSet, sync::atomic::Ordering};

use ecad_edit::Item;
use ecad_fill::{Control, Filled, fill, refill};
use ecad_model::{Board, DesignSettings};
use ecad_rules::{Change, ItemId, Rules};

use super::{Along, Wanted};
use crate::{background::on_few_cores, checks::strokes_of};

/// All the copper of a board, to go on from after an edit.
pub(super) struct Base {
    filled: Filled,
    /// That board with the copper its areas had. As long as nothing touches them they keep it, as it can be
    /// KiCad's, which differs a little from ours.
    board: Board,
    /// The areas whose copper reaches further than ours, so that they have to be filled with those beside them.
    strays: BTreeSet<ItemId>,
}

/// What came of filling areas again.
pub(super) struct Refilled {
    pub base: Base,
    /// The board with the new copper in the areas that were asked for.
    pub board: Board,
    /// No area is left with old copper.
    pub is_whole: bool,
}

/// Works out all copper of a board. `None` when it was stopped, and an error says why it cannot be done.
pub(super) fn first(board: Board, settings: &DesignSettings, along: &Along) -> Result<Option<Base>, String> {
    let rules = Rules::new(&board, settings, strokes_of);
    if !rules.problems().is_empty() {
        return Err("The project's own rules cannot all be read.".to_owned());
    }
    let made = along.follow(|control| {
        let filled = fill(rules, control)?;
        let strays = filled.strays(&board);
        Some((filled, strays))
    });
    Ok(made.map(|(filled, strays)| Base { filled, board, strays }))
}

/// Works out the copper after an edit. `None` when it was stopped.
pub(super) fn again(last: &Base, board: &Board, wanted: &Wanted, along: &Along) -> Option<Refilled> {
    let filled = along.follow(|control| refill(&last.filled, board, control))?;
    let mut strays = BTreeSet::new();
    if let Some(change) = Change::between(&last.board, board) {
        strays.extend(last.strays.iter().filter_map(|&area| change.now(area)));
    }
    let old = filled.with_strays(filled.needed(&last.filled, &last.board, board), &strays);
    let asked = match wanted {
        Wanted::Old => old.clone(),
        Wanted::All => filled.areas(),
        Wanted::Chosen(items) => {
            let is_chosen = |area: &ItemId| holder(*area).is_some_and(|item| items.contains(&item));
            filled.with_strays(filled.areas().into_iter().filter(is_chosen).collect(), &strays)
        }
    };
    let mut now = board.clone();
    filled.put_into(&mut now, &asked);
    // The areas that are still old go in here too, or they would pass for up to date the next time.
    let mut whole = now.clone();
    filled.put_into(&mut whole, &old);
    strays.retain(|area| !old.contains(area) && !asked.contains(area));
    Some(Refilled {
        base: Base {
            filled,
            board: whole,
            strays,
        },
        board: now,
        is_whole: old.iter().all(|area| asked.contains(area)),
    })
}

/// What to choose to choose an area.
fn holder(area: ItemId) -> Option<Item> {
    match area {
        ItemId::Zone(n) => Some(Item::Zone(n)),
        ItemId::FootprintZone(footprint, _) => Some(Item::Footprint(footprint)),
        _ => None,
    }
}

impl Along {
    fn follow<T: Send>(&self, work: impl FnOnce(&Control) -> T + Send) -> T {
        // It is not done before the new copper shows.
        let percent = |done: usize, all: usize| (done * 100 / all.max(1)).min(99);
        let tell = |done: usize, all: usize| self.percent.store(percent(done, all), Ordering::Relaxed);
        let control = Control {
            stop: Some(&self.stop),
            progress: Some(&tell),
        };
        on_few_cores(|| work(&control))
    }
}
