//! Which group everything is in, and what is in a group. Groups can be in groups.

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, Group};

use crate::item::Item;

/// The groups of one version of a board. Made anew after every step, which costs little: most of a board is in none.
pub struct Groups<'a> {
    board: &'a Board,
    by_number: HashMap<u32, &'a Group>,
    /// The group that a thing or another group is in.
    parent: HashMap<u32, u32>,
}

impl<'a> Groups<'a> {
    pub fn on(board: &'a Board) -> Self {
        let numbered = || board.groups.iter().filter_map(|g| Some((g.src?, g)));
        let parent = numbered().flat_map(|(n, g)| g.members.iter().map(move |&m| (m, n)));
        Self {
            board,
            by_number: numbered().collect(),
            parent: parent.collect(),
        }
    }

    pub fn get(&self, group: u32) -> Option<&'a Group> {
        self.by_number.get(&group).copied()
    }

    /// The groups a thing is in, from the closest to the outermost. A text of a part is in none.
    pub fn around(&self, item: Item) -> Vec<u32> {
        match item {
            Item::Property(..) => vec![],
            _ => item.src(self.board).map_or(vec![], |n| self.above(n)),
        }
    }

    /// The groups that a thing or a group is in, from the closest to the outermost.
    pub fn above(&self, number: u32) -> Vec<u32> {
        let up = std::iter::successors(self.parent.get(&number), |g| self.parent.get(g));
        // A damaged file may have groups inside each other, which this ends.
        up.take(self.by_number.len()).copied().collect()
    }

    /// The outermost group a thing is in, or the outermost inside of `inside` when that is around it.
    pub fn outermost(&self, item: Item, inside: Option<u32>) -> Option<u32> {
        let around = self.around(item);
        match inside.and_then(|g| around.iter().position(|&a| a == g)) {
            Some(at) => around[..at].last().copied(),
            None => around.last().copied(),
        }
    }

    /// Things with all that is in a group with any of them. Inside of a group that was gone into, only the groups in
    /// there count.
    pub fn whole_around(&self, items: Vec<Item>, inside: Option<u32>) -> Vec<Item> {
        if self.by_number.is_empty() {
            return items;
        }
        let wanted: HashSet<u32> = items.iter().filter_map(|&i| self.outermost(i, inside)).collect();
        if wanted.is_empty() {
            return items;
        }
        let known: HashSet<Item> = items.iter().copied().collect();
        let is_with = |i: &Item| self.outermost(*i, inside).is_some_and(|g| wanted.contains(&g));
        let others = all(self.board).filter(|i| !known.contains(i) && is_with(i));
        items.iter().copied().chain(others).collect()
    }

    /// Everything on the board in a group and in the groups inside it.
    pub fn items(&self, group: u32) -> Vec<Item> {
        let wanted = self.below(group);
        all(self.board)
            .filter(|i| i.src(self.board).is_some_and(|n| wanted.contains(&n)))
            .collect()
    }

    /// The numbers of a group, of everything in it and in the groups inside it.
    pub(crate) fn below(&self, group: u32) -> HashSet<u32> {
        let (mut found, mut left) = (HashSet::new(), vec![group]);
        while let Some(n) = left.pop() {
            if found.insert(n)
                && let Some(g) = self.get(n)
            {
                left.extend(&g.members);
            }
        }
        found
    }

    /// The groups that are there as a whole when these things are, inner ones too.
    pub(crate) fn whole(&self, things: &HashSet<u32>) -> HashSet<u32> {
        let touched: HashSet<u32> = things.iter().flat_map(|&n| self.above(n)).collect();
        let is_whole = |&g: &u32| {
            let below = self.below(g);
            below
                .iter()
                .all(|n| things.contains(n) || self.by_number.contains_key(n))
        };
        touched.into_iter().filter(is_whole).collect()
    }
}

/// Everything that stands on the board by itself.
fn all(board: &Board) -> impl Iterator<Item = Item> {
    fn numbered<T>(list: &[T], kind: fn(u32) -> Item) -> impl Iterator<Item = Item> {
        (0..list.len() as u32).map(kind)
    }
    numbered(&board.tracks, Item::Track)
        .chain(numbered(&board.vias, Item::Via))
        .chain(numbered(&board.zones, Item::Zone))
        .chain(numbered(&board.footprints, Item::Footprint))
        .chain(numbered(&board.shapes, Item::Shape))
        .chain(numbered(&board.texts, Item::Text))
}

/// Whether a group around the thing with this number is locked as a whole.
pub(crate) fn is_in_locked(board: &Board, number: u32) -> bool {
    if !board.groups.iter().any(|g| g.locked) {
        return false;
    }
    let groups = Groups::on(board);
    let above = groups.above(number);
    above.iter().any(|&g| groups.get(g).is_some_and(|g| g.locked))
}
