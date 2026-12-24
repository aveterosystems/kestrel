//! Some of the items of a board alone.

use std::{collections::HashMap, sync::Arc};

use ecad_model::*;

use crate::board::Item;

/// A board with only some items, and the number each has on the whole one.
pub(super) struct Chosen {
    pub board: Board,
    numbers: HashMap<Item, Item>,
}

impl Chosen {
    /// Items that the board does not have are left out. A piece of a footprint cannot be chosen alone.
    pub fn new(board: &Board, items: &[Item]) -> Self {
        let mut numbers = HashMap::new();
        macro_rules! some {
            ($kind:ident, $list:ident) => {{
                let of_kind = items.iter().filter_map(|i| match i {
                    Item::$kind(n) => Some((*n, board.$list.get(*n as usize)?.clone())),
                    _ => None,
                });
                let (own, list): (Vec<u32>, Vec<_>) = of_kind.unzip();
                numbers.extend((0..).zip(own).map(|(k, n)| (Item::$kind(k), Item::$kind(n))));
                Arc::new(list)
            }};
        }
        Self {
            board: Board {
                tracks: some!(Track, tracks),
                vias: some!(Via, vias),
                zones: some!(Zone, zones),
                footprints: some!(Footprint, footprints),
                shapes: some!(Shape, shapes),
                texts: some!(Text, texts),
                ..board.clone()
            },
            numbers,
        }
    }

    /// The number an item of this board has on the whole one.
    pub fn whole(&self, item: Item) -> Option<Item> {
        item.follow(|i| self.numbers.get(&i).copied())
    }
}
