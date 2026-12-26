//! Which copper may touch a net tie: a footprint that joins several nets on purpose.
//!
//! Ported from `IsNetTieExclusion` in KiCad's `pcbnew/drc/drc_engine.cpp` and from
//! `pcbnew/drc/drc_test_provider_copper_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{LayerId, NetId, Pad, Point};
use ecad_rules::Item;
use ecad_rules::shape::{self, Near, Outline};

use super::super::polygon;
use super::copper::Pair;

/// Whether one of the two is a part of a net tie, and the other meets it at the tie's pad of its
/// own net. Copper that touches that pad is joined to the tie, so it may be near all of it. The
/// drawing between the pads belongs to all their nets, so those need no distance to it.
pub(super) fn enters_tie(pair: &Pair, nets: [Option<NetId>; 2], near: &Near) -> bool {
    [(0, 1), (1, 0)].into_iter().any(|(copper, tie)| {
        let Some(net) = nets[copper].filter(|net| *net != NetId::NONE) else {
            return false;
        };
        if near.distance <= 0.0 && matches!(pair.items[tie], Item::Pad(..)) {
            return is_met_in_own_pad(net, pair, copper, tie);
        }
        let is_at_pad = |at| is_in_tie(net, pair.layer, at, pair.items[tie]);
        // KiCad only looks at the place where the two meet, which depends on how it cuts up outlines.
        let is_apart = near.distance > 0.0 && matches!(pair.items[tie], Item::Shape(..));
        let touches = |pad: Outline| is_apart || pad.touches(pair.outlines[copper]);
        is_at_pad(near.from) || is_at_pad(near.to) || tie_pads(net, pair.layer, pair.items[tie]).any(touches)
    })
}

/// Whether copper runs onto a pad of a net tie only where the pad of its own net is as well. Further on it
/// joins the nets beside the tie.
fn is_met_in_own_pad(net: NetId, pair: &Pair, copper: usize, tie: usize) -> bool {
    let own: Vec<_> = tie_pads(net, pair.layer, pair.items[tie]).collect();
    let own = Outline::new(own.into_iter().flat_map(|pad| pad.parts).collect());
    let met = polygon::shared(pair.outlines[copper], pair.outlines[tie]);
    !own.is_empty() && polygon::without(&met, &own).is_empty()
}

/// The pads of `net` in the net tie that `item` is a part of. KiCad also takes a pad that is only in the same part
/// for one of the tie, and so misses what is too near to it.
fn tie_pads(net: NetId, layer: LayerId, item: Item) -> impl Iterator<Item = Outline> {
    let footprint = item.footprint();
    let is_tied = move |p: &&Pad| {
        let groups = footprint.iter().flat_map(|f| &f.net_ties);
        let mut groups = groups.filter(|group| !matches!(item, Item::Pad(_, own) if !group.contains(&own.number)));
        p.net == net && p.layers.contains(layer) && groups.any(|group| group.contains(&p.number))
    };
    let pads = footprint
        .into_iter()
        .flat_map(move |f| f.pads.iter().filter(is_tied).map(move |p| (f, p)));
    pads.map(move |(f, p)| Outline::new(shape::pad(&p.on(layer), &f.place, super::TOLERANCE)))
}

/// Whether copper of `net` enters a pad of a net tie at `at`, on its way to the pad of its own net.
pub(super) fn is_in_tie(net: NetId, layer: LayerId, at: Point, item: Item) -> bool {
    tie_pads(net, layer, item).any(|pad| pad.contains(at))
}

/// Whether a drawing in a net tie leads to a pad of `net`, or to one that the tie joins to it.
pub(super) fn leads_to(net: NetId, layer: LayerId, item: Item, own: &Outline) -> bool {
    let Item::Shape(_, Some(footprint)) = item else {
        return false;
    };
    let is_on_net = |p: &Pad, number: &Arc<str>| p.net == net && p.number == *number;
    let leads = |group: &&Vec<_>| group.iter().any(|n| footprint.pads.iter().any(|p| is_on_net(p, n)));
    let joined = footprint.net_ties.iter().filter(leads);
    let mut numbers = joined.flatten();
    numbers.any(|number| {
        let mut pads = footprint
            .pads
            .iter()
            .filter(|p| p.number == *number && p.layers.contains(layer));
        pads.any(|p| Outline::new(shape::pad(&p.on(layer), &footprint.place, 0)).touches(own))
    })
}
