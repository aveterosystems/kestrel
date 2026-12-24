//! Copper of different nets that touches.

use ecad_model::{Board, LayerId, NetId};

use crate::item::{Item, ItemId};
use crate::{Connectivity, items::Items};

/// Two items that touch without having the same net. One of them may have none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Short {
    /// In the order of the board.
    pub items: [ItemId; 2],
    pub nets: [NetId; 2],
    /// The first layer they touch on.
    pub layer: LayerId,
}

impl Connectivity {
    /// Every place where copper of two nets touches, except the pads of a net tie that are meant to.
    pub fn shorts(&self) -> Vec<Short> {
        let mut shorts: Vec<_> = pairs(&self.items)
            .filter(|(a, b)| !tied(&self.board, a.id, b.id))
            .filter_map(|(a, b)| {
                Some(Short {
                    items: [a.id, b.id],
                    nets: [a.carried, b.carried],
                    layer: a.meets(b)?,
                })
            })
            .collect();
        shorts.sort_unstable_by_key(|short| short.items);
        shorts
    }
}

fn pairs(items: &Items) -> impl Iterator<Item = (&Item, &Item)> {
    items.iter().flat_map(|(_, a)| {
        let others = a.touching.iter().map(|&slot| &items[slot]);
        others
            .filter(|b| a.id < b.id && a.carried != b.carried)
            .map(move |b| (a, b))
    })
}

/// Whether two pads are in one group of a net tie.
fn tied(board: &Board, a: ItemId, b: ItemId) -> bool {
    let (
        ItemId::Pad { footprint, pad: a },
        ItemId::Pad {
            footprint: other,
            pad: b,
        },
    ) = (a, b)
    else {
        return false;
    };
    let Some(owner) = board.footprints.get(footprint).filter(|_| footprint == other) else {
        return false;
    };
    let number = |pad: usize| owner.pads.get(pad).map(|p| &p.number);
    let holds = |group: &[_], pad| number(pad).is_some_and(|n| group.contains(n));
    owner.net_ties.iter().any(|group| holds(group, a) && holds(group, b))
}
