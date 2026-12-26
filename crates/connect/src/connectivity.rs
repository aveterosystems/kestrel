//! The state: what the board's copper is joined to, kept up with the board.

use std::sync::Arc;

use ecad_model::*;
use rayon::prelude::*;

use crate::carried;
use crate::clusters::clusters;
use crate::item::{Item, ItemId, Slot};
use crate::items::Items;
use crate::loose::{dangling_end, loose_end};
use crate::places::Places;
use crate::ratsnest::{Link, Order, links};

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
        reordered(&before, board).for_each(mark);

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
        self.join_inside(&slots);
        slots
    }

    /// Joins the pads of new parts that are jumpers. A part comes and goes with all of its pads.
    ///
    /// Ported from `CN_CONNECTIVITY_ALGO::updateJumperPads` in KiCad's
    /// `pcbnew/connectivity/connectivity_algo.cpp`.
    /// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
    fn join_inside(&mut self, came: &[Slot]) {
        let of_pad = |&slot: &Slot| match self.items[slot].id {
            ItemId::Pad { footprint, .. } => Some(footprint),
            _ => None,
        };
        let mut parts: Vec<usize> = came.iter().filter_map(of_pad).collect();
        parts.dedup();
        for index in parts {
            let part = &self.board.footprints[index];
            for group in jumpers(part) {
                let slots = group
                    .into_iter()
                    .filter_map(|pad| self.places.get(ItemId::Pad { footprint: index, pad }));
                let slots: Vec<Slot> = slots.collect();
                for pair in slots.windows(2) {
                    self.items[pair[0]].inside.push(pair[1]);
                    self.items[pair[1]].inside.push(pair[0]);
                }
            }
        }
    }

    /// Works out the clusters and missing connections of some nets again.
    fn refresh(&mut self, stale: &[bool]) -> Vec<NetId> {
        self.nets.resize(stale.len(), NetCopper::default());
        let found = clusters(&mut self.items, stale);
        let items = &self.items;
        let nets: Vec<_> = found
            .into_par_iter()
            .map(|(net, clusters)| {
                let links = links(items, &clusters, self.order_of(net));
                (net, NetCopper { clusters, links })
            })
            .collect();
        let refreshed = nets.iter().map(|(net, _)| *net).collect();
        for (net, copper) in nets {
            self.nets[net.0 as usize] = copper;
        }
        refreshed
    }

    /// The order that a net asks for, while the pad it starts from is there and on the net.
    fn order_of(&self, net: NetId) -> Option<Order> {
        let topology = &self.board.routing_of(net)?.topology;
        let (footprint, pad) = self.board.pad_named(topology.start()?, net)?;
        let start = self.places.get(ItemId::Pad { footprint, pad })?;
        Some(match topology {
            Topology::Star(_) => Order::Star(start),
            _ => Order::DaisyChain(start),
        })
    }

    /// Those of these nets with connections left to make: the ones of a higher priority first, and else in the order they
    /// are given.
    pub fn nets_to_route(&self, nets: impl IntoIterator<Item = NetId>) -> Vec<NetId> {
        let mut open: Vec<NetId> = nets.into_iter().filter(|&net| self.missing_on(net) > 0).collect();
        let priority = |net: &NetId| self.board.routing_of(*net).map_or(0, |own| own.priority);
        open.sort_by_key(|net| std::cmp::Reverse(priority(net)));
        open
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

    /// Whether an item has copper on a layer within `reach` of a place.
    pub fn reaches(&self, item: ItemId, p: Point, reach: f64, layer: LayerId) -> bool {
        let slot = self.places.get(item);
        slot.is_some_and(|slot| self.items[slot].covers(p, reach, [layer].into_iter().collect()))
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

    /// The ratsnest: the lines that would make every connection that is left, in the order a net asks for or else the
    /// shortest.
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

    /// Ends of tracks that nothing meets, where a short track wholly within a pad or via counts as well, as KiCad's
    /// cleaner finds them.
    pub fn dangling_tracks(&self) -> Vec<End> {
        let ends = self.items.iter().filter_map(|(slot, item)| {
            Some(End {
                item: item.id,
                at: dangling_end(&self.items, slot)?,
            })
        });
        let mut ends: Vec<_> = ends.collect();
        ends.sort_unstable_by_key(|end| end.item);
        ends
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

/// The nets whose pads are to be joined in another order than before.
fn reordered<'a>(before: &'a Board, after: &'a Board) -> impl Iterator<Item = NetId> + 'a {
    let is_asked = !(before.net_routing.is_empty() && after.net_routing.is_empty());
    let nets = 0..if is_asked { after.nets.len() as u32 } else { 0 };
    let order = |board: &'a Board, net| {
        board
            .routing_of(net)
            .map(|own| &own.topology)
            .filter(|t| t.start().is_some())
    };
    nets.map(NetId)
        .filter(move |&net| order(before, net) != order(after, net))
}

/// The pads that a part joins inside, by their places in its list.
fn jumpers(part: &Footprint) -> Vec<Vec<usize>> {
    let places = |wanted: &dyn Fn(&Pad) -> bool| {
        let pads = part.pads.iter().enumerate();
        pads.filter(|(_, pad)| wanted(pad)).map(|(place, _)| place).collect()
    };
    let named = part
        .joined_pads
        .iter()
        .map(|group| places(&|pad| group.contains(&pad.number)));
    let mut groups: Vec<Vec<usize>> = named.collect();
    if part.same_numbers_join {
        let is_first = |place: usize| {
            part.pads[..place]
                .iter()
                .all(|pad| pad.number != part.pads[place].number)
        };
        let first = (0..part.pads.len()).filter(|&place| is_first(place));
        groups.extend(first.map(|place| places(&|pad| pad.number == part.pads[place].number)));
    }
    groups
}

// The state is handed to and from background threads.
const _: () = {
    const fn sent<T: Send + Sync>() {}
    sent::<Connectivity>();
    sent::<Arc<Board>>();
};
