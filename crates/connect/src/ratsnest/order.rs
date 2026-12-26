//! Lines in the order that a net asks for: one pad after the other, or all from one pad.
//!
//! The order goes by where the pads are and not by what copper joins already, so it stays the same while a net is
//! being routed and changes only when parts move.

use ecad_model::Point;

use super::{Groups, Link};
use crate::item::{ItemId, Slot};
use crate::items::Items;

/// How the pads of a net are to be joined, from the pad in this slot.
#[derive(Clone, Copy)]
pub(crate) enum Order {
    DaisyChain(Slot),
    Star(Slot),
}

struct Pad {
    slot: Slot,
    at: Point,
    cluster: usize,
}

/// The lines that are still missing in that order. Pads that copper joins already get none, whatever way it runs.
pub(super) fn ordered(items: &Items, clusters: &[&Vec<Slot>], order: Order, groups: &mut Groups) -> Vec<Link> {
    let mut pads = pads(items, clusters);
    let (Order::DaisyChain(start) | Order::Star(start)) = order;
    let Some(first) = pads.iter().position(|pad| pad.slot == start) else {
        return Vec::new();
    };
    pads.swap(0, first);
    let hops: Vec<[usize; 2]> = match order {
        Order::DaisyChain(_) => {
            chain(&mut pads);
            (1..pads.len()).map(|n| [n - 1, n]).collect()
        }
        Order::Star(_) => {
            let hub = pads[0].at;
            pads[1..].sort_by(|a, b| hub.distance(a.at).total_cmp(&hub.distance(b.at)));
            (1..pads.len()).map(|n| [0, n]).collect()
        }
    };
    let missing = hops.into_iter().map(|hop| hop.map(|n| &pads[n]));
    let missing = missing.filter(|[a, b]| groups.join(a.cluster, b.cluster));
    missing.map(|[a, b]| line(items, clusters, a, b)).collect()
}

/// The pads of a net in the order of the board.
fn pads(items: &Items, clusters: &[&Vec<Slot>]) -> Vec<Pad> {
    let mut pads = Vec::new();
    for (cluster, slots) in clusters.iter().enumerate() {
        let is_pad = |slot: &&Slot| matches!(items[**slot].id, ItemId::Pad { .. });
        let own = slots.iter().filter(is_pad).filter_map(|&slot| {
            let at = *items[slot].anchors.first()?;
            Some(Pad { slot, at, cluster })
        });
        pads.extend(own);
    }
    pads.sort_unstable_by_key(|pad| items[pad.slot].id);
    pads
}

/// Beyond this many pads a chain goes to the nearest pad each time and is not made shorter.
const MOST_IMPROVED: usize = 200;
const MOST_ROUNDS: usize = 20;

/// Puts the pads in the order of a short chain from the first: always to the nearest, and then with stretches turned
/// round as long as that makes it shorter.
// shortcut: this can stop a little above the very shortest chain, compare more orders if one is ever seen to.
fn chain(pads: &mut [Pad]) {
    for n in 1..pads.len() {
        let from = pads[n - 1].at;
        let left = (n..pads.len()).min_by(|&a, &b| from.distance(pads[a].at).total_cmp(&from.distance(pads[b].at)));
        pads.swap(n, left.unwrap_or(n));
    }
    let rounds = if pads.len() > MOST_IMPROVED { 0 } else { MOST_ROUNDS };
    for _ in 0..rounds {
        if !shorten(pads) {
            break;
        }
    }
}

/// Turns each stretch round that makes the chain shorter. False when there is none.
fn shorten(pads: &mut [Pad]) -> bool {
    let mut is_shorter = false;
    for from in 1..pads.len() {
        for to in from + 1..pads.len() {
            let hop = |a: usize, b: usize| pads.get(b).map_or(0.0, |b| pads[a].at.distance(b.at));
            let before = hop(from - 1, from) + hop(to, to + 1);
            let turned = hop(from - 1, to) + hop(from, to + 1);
            if turned < before - 1.0 {
                pads[from..=to].reverse();
                is_shorter = true;
            }
        }
    }
    is_shorter
}

/// From pad to pad. Where only one pad is on a piece of copper, the line meets whatever of it is nearest, such as the
/// end of a track that is on its way.
fn line(items: &Items, clusters: &[&Vec<Slot>], a: &Pad, b: &Pad) -> Link {
    let to = nearest(items, clusters[b.cluster], b, a.at);
    let from = nearest(items, clusters[a.cluster], a, to.1);
    Link { from, to }
}

fn nearest(items: &Items, cluster: &[Slot], pad: &Pad, to: Point) -> (Slot, Point) {
    let pads = cluster
        .iter()
        .filter(|&&slot| matches!(items[slot].id, ItemId::Pad { .. }));
    if pads.count() > 1 {
        return (pad.slot, pad.at);
    }
    let anchors = cluster
        .iter()
        .flat_map(|&slot| items[slot].anchors.iter().map(move |&at| (slot, at)));
    let nearest = anchors.min_by(|a, b| a.1.distance(to).total_cmp(&b.1.distance(to)));
    nearest.unwrap_or((pad.slot, pad.at))
}
