//! The shortest lines that would join the clusters of a net.
//!
//! - `span`: which clusters to join, going by the anchors of their items
//! - `ends`: moves the ends of those lines to where filled zones come nearest
//!
//! Ported from KiCad's `pcbnew/ratsnest/ratsnest_data.cpp`.
//! Copyright (C) 2013-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod ends;
mod span;

use ecad_model::Point;

use crate::item::Slot;
use crate::items::Items;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub from: (Slot, Point),
    pub to: (Slot, Point),
}

/// The missing connections of one net.
pub(crate) fn links(items: &Items, clusters: &[Vec<Slot>]) -> Vec<Link> {
    // A piece of a zone that joins nothing was left there on purpose.
    let joins = |cluster: &&Vec<Slot>| !matches!(cluster[..], [only] if items[only].is_fill());
    let clusters: Vec<_> = clusters.iter().filter(joins).collect();
    if clusters.len() < 2 {
        return Vec::new();
    }
    let mut links = span::span(items, &clusters);
    links.iter_mut().for_each(|link| ends::settle(items, link));
    links
}
