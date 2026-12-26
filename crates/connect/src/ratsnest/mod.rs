//! The shortest lines that would join the clusters of a net.
//!
//! - `order`: the lines that a net with an order of its own asks for, which come first
//! - `span`: which clusters to join, going by the anchors of their items
//! - `ends`: moves the ends of those lines to where filled zones come nearest
//!
//! Ported from KiCad's `pcbnew/ratsnest/ratsnest_data.cpp`.
//! Copyright (C) 2013-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod ends;
mod order;
mod span;

use ecad_model::Point;

use crate::item::Slot;
use crate::items::Items;

pub(crate) use order::Order;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub from: (Slot, Point),
    pub to: (Slot, Point),
}

/// The missing connections of one net.
pub(crate) fn links(items: &Items, clusters: &[Vec<Slot>], order: Option<Order>) -> Vec<Link> {
    // Zones that lead to nothing else were left there on purpose.
    let joins = |cluster: &&Vec<Slot>| !cluster.iter().all(|&slot| items[slot].is_fill());
    let clusters: Vec<_> = clusters.iter().filter(joins).collect();
    if clusters.len() < 2 {
        return Vec::new();
    }
    let mut groups = Groups((0..clusters.len()).collect());
    let mut links = order.map_or_else(Vec::new, |order| order::ordered(items, &clusters, order, &mut groups));
    let mut others = span::span(items, &clusters, &mut groups);
    others.iter_mut().for_each(|link| ends::settle(items, link));
    links.append(&mut others);
    links
}

/// Which clusters are joined so far: each points to another of its group, or to itself.
struct Groups(Vec<usize>);

impl Groups {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// `false` when they already were.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
        a != b
    }
}
