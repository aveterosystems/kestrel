//! Copper of different nets that touches.

use ecad_model::{Footprint, LayerId, NetId, Pad};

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
    /// Every place where copper of two nets touches, except where a footprint is made to do so.
    pub fn shorts(&self) -> Vec<Short> {
        let mut shorts: Vec<_> = pairs(&self.items)
            .filter(|(a, b)| !self.is_meant(a, b))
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

    /// Ported from `testPadAgainstItem` in KiCad's `drc_test_provider_copper_clearance.cpp` and
    /// `DRC_ENGINE::IsNetTieExclusion` in `drc_engine.cpp`, both in `pcbnew/drc`.
    /// Copyright The KiCad Developers, see AUTHORS.txt for contributors.
    fn is_meant(&self, a: &Item, b: &Item) -> bool {
        let within = match (footprint_of(a.id), footprint_of(b.id)) {
            (Some(a), Some(b)) if a == b => self.board.footprints.get(a),
            _ => None,
        };
        let one_part = within.is_some_and(|footprint| match (a.id, b.id) {
            (ItemId::Pad { pad: a, .. }, ItemId::Pad { pad: b, .. }) => {
                let pads = [a, b].map(|pad| &footprint.pads[pad]);
                in_one_tie(footprint, pads) || self.is_one_pad(pads)
            }
            (ItemId::Pad { pad, .. }, _) | (_, ItemId::Pad { pad, .. }) => is_tied(footprint, &footprint.pads[pad]),
            _ => false,
        });
        one_part || self.leads_to_tie(a, b) || self.leads_to_tie(b, a)
    }

    /// Pads that share a number are one pad, whatever nets were made up for those left open.
    fn is_one_pad(&self, [a, b]: [&Pad; 2]) -> bool {
        let is_open = |net: NetId| {
            let name = self.board.nets.get(net.0 as usize).map_or("", |net| &net.name);
            name.rsplit('/')
                .next()
                .is_some_and(|name| name.starts_with("unconnected-("))
        };
        let has_none = a.net == NetId::NONE || b.net == NetId::NONE;
        a.number == b.number && (has_none || is_open(a.net) && is_open(b.net))
    }

    /// Whether `item` touches a net tie at the pad for its own net, where it covers the rest too.
    // shortcut: KiCad asks for the two to meet on that pad itself, and this for the item to reach it
    // anywhere. Compare places if a track over a net tie ever hides a short.
    fn leads_to_tie(&self, item: &Item, tie: &Item) -> bool {
        footprint_of(tie.id).is_some_and(|index| {
            let footprint = &self.board.footprints[index];
            item.touching.iter().any(|&slot| match self.items[slot].id {
                ItemId::Pad { footprint: owner, pad } => {
                    let pad = &footprint.pads.get(pad).filter(|_| owner == index);
                    pad.is_some_and(|pad| pad.net == item.carried && is_tied(footprint, pad))
                }
                _ => false,
            })
        })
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

fn footprint_of(id: ItemId) -> Option<usize> {
    match id {
        ItemId::Pad { footprint, .. } | ItemId::Drawn { footprint, .. } => Some(footprint),
        _ => None,
    }
}

fn is_tied(footprint: &Footprint, pad: &Pad) -> bool {
    in_one_tie(footprint, [pad, pad])
}

fn in_one_tie(footprint: &Footprint, pads: [&Pad; 2]) -> bool {
    let mut groups = footprint.net_ties.iter();
    groups.any(|group| pads.iter().all(|pad| group.contains(&pad.number)))
}
