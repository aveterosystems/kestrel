//! What belongs together: one thing in the file may be several on the board, such as the lines and the text
//! of a dimension, or a track and the opening above it in the mask, and things may be in a group. Those go
//! together or not at all.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use ecad_model::{Board, Group, Source};

use super::Error;
use crate::groups::Groups;
use crate::item::Item;

/// Items sorted into what a command may touch and what is locked.
#[derive(Default)]
pub(super) struct Units {
    pub free: Vec<Vec<Item>>,
    pub locked: Vec<Vec<Item>>,
    /// The groups that are among the items as a whole, by their `src`, and what is in them.
    pub groups: HashSet<u32>,
    pub in_groups: HashSet<u32>,
}

impl Units {
    /// Each thing by itself, whatever group it is in.
    pub fn each(board: &Board, items: &[Item]) -> Result<Self, Error> {
        if let Some(&item) = items.iter().find(|i| !i.is_on(board)) {
            return Err(Error::NoItem(item));
        }
        let wanted: BTreeSet<Item> = items.iter().copied().collect();
        let mut units = Vec::new();
        let mut together: BTreeMap<u32, Vec<Item>> = BTreeMap::new();
        for &item in &wanted {
            match item {
                // A part takes its texts along anyway.
                Item::Property(f, _) if wanted.contains(&Item::Footprint(f)) => {}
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
        let all = Groups::on(board);
        let groups = all.whole(&units.iter().filter_map(|u| number(board, u)).collect());
        let in_locked = |n: u32| all.above(n).iter().any(|&g| all.get(g).is_some_and(|g| g.locked));
        let is_locked = |unit: &Vec<Item>| {
            unit.iter().any(|i| i.is_locked_alone(board)) || number(board, unit).is_some_and(in_locked)
        };
        let (locked, free) = units.into_iter().partition(is_locked);
        Ok(Self {
            free,
            locked,
            in_groups: groups.iter().flat_map(|&g| all.below(g)).collect(),
            groups,
        })
    }

    /// The same, with every group that is there as a whole as one unit. It is locked when anything in it is.
    pub fn of(board: &Board, items: &[Item]) -> Result<Self, Error> {
        let each = Self::each(board, items)?;
        if each.groups.is_empty() {
            return Ok(each);
        }
        let all = Groups::on(board);
        let outermost = |unit: &Vec<Item>| {
            let above = all.above(number(board, unit).filter(|n| each.in_groups.contains(n))?);
            above.into_iter().rfind(|g| each.groups.contains(g))
        };
        let (mut alone, mut merged) = (Self::default(), BTreeMap::<u32, (Vec<Item>, bool)>::new());
        for (units, is_locked) in [(&each.free, false), (&each.locked, true)] {
            for unit in units {
                match outermost(unit) {
                    Some(group) => {
                        let whole = merged.entry(group).or_default();
                        whole.0.extend(unit);
                        whole.1 |= is_locked;
                    }
                    None if is_locked => alone.locked.push(unit.clone()),
                    None => alone.free.push(unit.clone()),
                }
            }
        }
        for (unit, is_locked) in merged.into_values() {
            if is_locked { &mut alone.locked } else { &mut alone.free }.push(unit);
        }
        Ok(Self {
            groups: each.groups,
            in_groups: each.in_groups,
            ..alone
        })
    }

    /// The same, to be moved or copied. That would tear a group apart that has more in it than the board shows.
    pub fn to_move(board: &Board, items: &[Item]) -> Result<Self, Error> {
        let units = Self::of(board, items)?;
        let is_torn = |g: &Group| g.has_more && g.src.is_some_and(|n| units.groups.contains(&n));
        if board.groups.iter().any(is_torn) {
            return Err(Error::Unfit(
                "This group has an image or something else in it that cannot be moved here yet, so it stays.",
            ));
        }
        Ok(units)
    }

    pub fn all(&self) -> Vec<Vec<Item>> {
        self.free.iter().chain(&self.locked).cloned().collect()
    }
}

/// The number that groups know a unit by. Texts of parts are in none.
fn number(board: &Board, unit: &[Item]) -> Source {
    match unit.first()? {
        Item::Property(..) => None,
        item => item.src(board),
    }
}

/// What a command about some items would touch, and what it would leave alone because it is locked. Things that
/// belong together are all in there when one of them is asked for.
pub fn movable(board: &Board, items: &[Item]) -> Result<(Vec<Item>, Vec<Item>), Error> {
    let units = Units::to_move(board, items)?;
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
