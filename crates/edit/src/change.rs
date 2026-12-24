//! What a step did, so that everything worked out from the board can catch up with it alone.

use ecad_model::{Board, Rect};

use crate::bounds::{around, reach};
use crate::item::Item;

/// The items of one step, and where they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Items that are still there, in order. A step that has any keeps all numbers as they were.
    pub changed: Vec<Item>,
    /// Items that are gone, in order, with the numbers they had before.
    pub removed: Vec<Item>,
    /// Items that are new or back again, in order, with the numbers they have now.
    pub added: Vec<Item>,
    /// Around what changed or went, as it was, texts included. Empty when nothing was there.
    pub before: Rect,
    /// Around what changed or came, as it is now.
    pub after: Rect,
}

impl Change {
    pub(crate) fn between(old: &Board, new: &Board, changed: Vec<Item>, removed: Vec<Item>, added: Vec<Item>) -> Self {
        let all = |board: &Board, items: [&[Item]; 2]| around(items.concat().iter().map(|&i| reach(board, i)));
        Self {
            before: all(old, [&changed, &removed]),
            after: all(new, [&changed, &added]),
            changed,
            removed,
            added,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty() && self.added.is_empty()
    }

    /// The number an item has after the step, or `None` when it is gone.
    pub fn follow(&self, item: Item) -> Option<Item> {
        if let Item::Property(f, p) = item {
            let Some(Item::Footprint(f)) = self.follow(Item::Footprint(f)) else {
                return None;
            };
            return Some(Item::Property(f, p));
        }
        let gone = self.removed.partition_point(|&r| r < item);
        if self.removed.get(gone) == Some(&item) {
            return None;
        }
        let (kind, number) = split(item);
        let first = self.removed.partition_point(|&r| r < kind(0));
        let mut number = number - (gone - first) as u32;
        for &a in self.added.iter().filter(|&&a| kind(split(a).1) == a) {
            if a <= kind(number) {
                number += 1;
            } else {
                break;
            }
        }
        Some(kind(number))
    }

    /// The change of going back.
    pub(crate) fn reversed(&self) -> Self {
        Self {
            changed: self.changed.clone(),
            removed: self.added.clone(),
            added: self.removed.clone(),
            before: self.after,
            after: self.before,
        }
    }
}

/// The kind of an item and its number in the list of that kind.
fn split(item: Item) -> (fn(u32) -> Item, u32) {
    match item {
        Item::Track(n) => (Item::Track, n),
        Item::Via(n) => (Item::Via, n),
        Item::Zone(n) => (Item::Zone, n),
        Item::Footprint(n) | Item::Property(n, _) => (Item::Footprint, n),
        Item::Shape(n) => (Item::Shape, n),
        Item::Text(n) => (Item::Text, n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_follows_a_deletion_and_its_undo() {
        let change = Change {
            changed: vec![],
            removed: vec![Item::Track(1), Item::Track(3), Item::Footprint(0)],
            added: vec![],
            before: Rect::EMPTY,
            after: Rect::EMPTY,
        };
        let kept = [
            (Item::Track(0), Item::Track(0)),
            (Item::Track(2), Item::Track(1)),
            (Item::Track(4), Item::Track(2)),
            (Item::Via(5), Item::Via(5)),
            (Item::Property(2, 1), Item::Property(1, 1)),
        ];
        for (old, new) in kept {
            assert_eq!(change.follow(old), Some(new));
            assert_eq!(change.reversed().follow(new), Some(old));
        }
        for gone in [Item::Track(3), Item::Property(0, 0)] {
            assert_eq!(change.follow(gone), None);
        }
    }
}
