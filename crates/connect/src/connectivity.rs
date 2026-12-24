//! The state: what the board's copper is joined to, kept up with the board.

use std::sync::Arc;

use ecad_model::*;
use rayon::prelude::*;

use crate::carried;
use crate::clusters::clusters;
use crate::item::{Item, ItemId, Slot};
use crate::items::Items;
use crate::loose::loose_end;
use crate::places::Places;
use crate::ratsnest::{Link, links};

/// Which copper of a board is joined, and what is still missing.
///
/// Items are named by their place in the lists of the board that it was last brought up to date with.
#[derive(Clone, Default)]
pub struct Connectivity {
    pub(crate) board: Board,
    pub(crate) items: Items,
    pub(crate) places: Places,
    /// One for each net of the board.
    nets: Vec<NetCopper>,
}

/// The copper of one net.
#[derive(Clone, Default)]
struct NetCopper {
    clusters: Vec<Vec<Slot>>,
    links: Vec<Link>,
}

/// A connection that is still to be made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub net: NetId,
    pub from: End,
    pub to: End,
}

/// Where a line of the ratsnest ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub item: ItemId,
    pub at: Point,
}

impl Connectivity {
    /// Works out everything for a board.
    pub fn new(board: &Board) -> Self {
        let mut state = Self::default();
        state.update(board);
        state
    }

    /// Brings the state up to date with a changed board, and gives the nets it had to look at again.
    ///
    /// What changed is found by comparing the two boards, which is quick because a [`Board`] shares
    /// the lists and parts that stayed the same. Only the copper that changed, what it touches and
    /// the nets of both are worked out again. The result is the same as that of [`Self::new`].
    pub fn update(&mut self, board: &Board) -> Vec<NetId> {
        if self.board.layers != board.layers {
            *self = Self::default();
        }
        let before = std::mem::replace(&mut self.board, board.clone());
        let (went, came) = self.places.follow(&before, board, &mut self.items);

        let mut stale = vec![false; board.nets.len()];
        let mut mark = |net: NetId| {
            if let Some(stale) = stale.get_mut(net.0 as usize) {
                *stale = true;
            }
        };
        went.iter().for_each(|&slot| mark(self.items[slot].carried));
        let mut stirred = self.items.remove(&went);
        let came = self.seat(came);
        came.iter().for_each(|&slot| stirred.extend(&self.items[slot].touching));
        stirred.extend(&came);
        stirred.sort_unstable();
        stirred.dedup();

        for (slot, before) in carried::settle(&mut self.items, &stirred) {
            mark(before);
            mark(self.items[slot].carried);
            stirred.push(slot);
        }
        came.iter().for_each(|&slot| mark(self.items[slot].carried));

        let ends: Vec<_> = stirred.par_iter().map(|&slot| loose_end(&self.items, slot)).collect();
        for (slot, loose) in stirred.into_iter().zip(ends) {
            self.items[slot].loose = loose;
        }
        self.refresh(&stale)
    }

    fn seat(&mut self, came: Vec<Item>) -> Vec<Slot> {
        let ids: Vec<ItemId> = came.iter().map(|item| item.id).collect();
        let slots = self.items.add(came);
        for (id, &slot) in ids.into_iter().zip(&slots) {
            self.places.set(id, slot);
        }
        slots
    }

    /// Works out the clusters and missing connections of some nets again.
    fn refresh(&mut self, stale: &[bool]) -> Vec<NetId> {
        self.nets.resize(stale.len(), NetCopper::default());
        let found = clusters(&mut self.items, stale);
        let items = &self.items;
        let nets: Vec<_> = found
            .into_par_iter()
            .map(|(net, clusters)| {
                let links = links(items, &clusters);
                (net, NetCopper { clusters, links })
            })
            .collect();
        let refreshed = nets.iter().map(|(net, _)| *net).collect();
        for (net, copper) in nets {
            self.nets[net.0 as usize] = copper;
        }
        refreshed
    }

    /// The net an item counts as. It differs from the board's when the item takes the net of a pad
    /// it leads to. `None` when there is no copper there.
    pub fn net_of(&self, item: ItemId) -> Option<NetId> {
        Some(self.items[self.places.get(item)?].carried)
    }

    /// What touches an item and has the same net.
    pub fn joined_to(&self, item: ItemId) -> Vec<ItemId> {
        let slot = self.places.get(item);
        let mut joined: Vec<_> = slot
            .into_iter()
            .flat_map(|slot| self.items.connected(slot))
            .map(|(_, other)| other.id)
            .collect();
        joined.sort_unstable();
        joined
    }

    /// The separate pieces that the copper of a net is in.
    pub fn clusters(&self, net: NetId) -> impl Iterator<Item = Vec<ItemId>> + '_ {
        let copper = self.nets.get(net.0 as usize);
        copper
            .into_iter()
            .flat_map(|copper| &copper.clusters)
            .map(|cluster| self.named(cluster))
    }

    /// Everything that copper joins an item to, itself included. Empty without a net.
    pub fn cluster_of(&self, item: ItemId) -> Vec<ItemId> {
        let cluster = self.places.get(item).and_then(|slot| {
            let item = &self.items[slot];
            let copper = self.nets.get(item.carried.0 as usize)?;
            copper.clusters.get(item.cluster as usize)
        });
        cluster.map_or_else(Vec::new, |cluster| self.named(cluster))
    }

    fn named(&self, cluster: &[Slot]) -> Vec<ItemId> {
        cluster.iter().map(|&slot| self.items[slot].id).collect()
    }

    /// Everything on a net, in the order of the board.
    pub(crate) fn members(&self, net: NetId) -> impl Iterator<Item = Slot> + '_ {
        let copper = self.nets.get(net.0 as usize);
        copper
            .into_iter()
            .flat_map(|copper| copper.clusters.iter().flatten().copied())
    }

    /// How many connections are left to make.
    pub fn missing(&self) -> usize {
        self.nets.iter().map(|copper| copper.links.len()).sum()
    }

    /// How many connections are left to make on one net.
    pub fn missing_on(&self, net: NetId) -> usize {
        self.nets.get(net.0 as usize).map_or(0, |copper| copper.links.len())
    }

    /// The ratsnest: the shortest lines that would make every connection that is left.
    pub fn lines(&self) -> impl Iterator<Item = Line> + '_ {
        (0..self.nets.len()).flat_map(|net| self.lines_of(NetId(net as u32)))
    }

    /// The ratsnest of one net.
    pub fn lines_of(&self, net: NetId) -> impl Iterator<Item = Line> + '_ {
        let end = |(slot, at): (Slot, Point)| End {
            item: self.items[slot].id,
            at,
        };
        let links = self
            .nets
            .get(net.0 as usize)
            .into_iter()
            .flat_map(|copper| &copper.links);
        links.map(move |link| Line {
            net,
            from: end(link.from),
            to: end(link.to),
        })
    }

    /// Where a track has an end that nothing meets, or a via that joins fewer than two layers.
    pub fn loose_end(&self, item: ItemId) -> Option<Point> {
        self.items[self.places.get(item)?].loose
    }

    /// Ends of tracks that nothing meets, and vias that join fewer than two layers.
    pub fn loose_ends(&self) -> Vec<End> {
        let ends = self.items.iter().filter_map(|(_, item)| {
            Some(End {
                item: item.id,
                at: item.loose?,
            })
        });
        let mut ends: Vec<_> = ends.collect();
        ends.sort_unstable_by_key(|end| end.item);
        ends
    }
}

// The state is handed to and from background threads.
const _: () = {
    const fn sent<T: Send + Sync>() {}
    sent::<Connectivity>();
    sent::<Arc<Board>>();
};
