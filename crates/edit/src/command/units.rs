//! What belongs together: one thing in the file may be several on the board, such as the lines and the text
//! of a dimension, or a track and the opening above it in the mask. Those go together or not at all.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::{Board, Source};

use super::Error;
use crate::item::Item;

/// Items sorted into what a command may touch and what is locked.
pub(super) struct Units {
    pub free: Vec<Vec<Item>>,
    pub locked: Vec<Vec<Item>>,
}

impl Units {
    pub fn of(board: &Board, items: &[Item]) -> Result<Self, Error> {
        if let Some(&item) = items.iter().find(|i| !i.is_on(board)) {
            return Err(Error::NoItem(item));
        }
        let mut wanted: BTreeSet<Item> = items.iter().copied().collect();
        // A part takes its texts along anyway.
        wanted.retain(|i| !matches!(i, Item::Property(f, _) if items.contains(&Item::Footprint(*f))));
        let mut units = Vec::new();
        let mut together: BTreeMap<u32, Vec<Item>> = BTreeMap::new();
        for item in wanted {
            match item {
                Item::Track(_) | Item::Shape(_) | Item::Text(_) => match item.src(board) {
                    Some(src) => drop(together.entry(src).or_default()),
                    None => units.push(vec![item]),
                },
                _ => units.push(vec![item]),
            }
        }
        if !together.is_empty() {
            gather(board, &mut together);
            units.extend(together.into_values());
        }
        let (locked, free) = units.into_iter().partition(|u| u.iter().any(|i| i.is_locked(board)));
        Ok(Self { free, locked })
    }
}

/// What a command about some items would touch, and what it would leave alone because it is locked. Things that
/// belong together are all in there when one of them is asked for.
pub fn movable(board: &Board, items: &[Item]) -> Result<(Vec<Item>, Vec<Item>), Error> {
    let units = Units::of(board, items)?;
    Ok((units.free.concat(), units.locked.concat()))
}

/// Fills in every item that has one of these numbers.
fn gather(board: &Board, together: &mut BTreeMap<u32, Vec<Item>>) {
    let mut add = |src: Source, item: Item| {
        if let Some(unit) = src.and_then(|n| together.get_mut(&n)) {
            unit.push(item);
        }
    };
    (0..).zip(&*board.tracks).for_each(|(n, t)| add(t.src, Item::Track(n)));
    (0..).zip(&*board.shapes).for_each(|(n, s)| add(s.src, Item::Shape(n)));
    (0..).zip(&*board.texts).for_each(|(n, t)| add(t.src, Item::Text(n)));
}
