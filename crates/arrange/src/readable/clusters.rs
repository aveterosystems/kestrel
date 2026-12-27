//! Which blocks are drawn as one connected piece.
//!
//! Blocks of one group that share signals belong together. Where that makes more than fits a reader's eye, it is
//! split where few nets cross: A. Clauset, M. E. J. Newman and C. Moore, "Finding community structure in very large
//! networks" (Physical Review E 70, 2004), join the two sets whose nets gain most over chance until none gain.

use std::collections::{BTreeMap, BTreeSet};

use super::blocks::Block;
use crate::circuit::{Circuit, NetKind};

/// The most parts that are drawn as one piece, about what fits on a page beside others.
const MOST: usize = 36;

/// The most parts of something that only hangs on a supply, such as a light with its resistor, and goes to the part
/// it is next to in the request. A whole row of capacitors is one block of these.
const SMALL: usize = 8;

/// Sets of blocks, each a place in `blocks`, in the order of their first parts.
pub(super) fn clusters(circuit: &Circuit, blocks: &[Block]) -> Vec<Vec<usize>> {
    let weights = weights(circuit, blocks);
    let mut sets: Vec<BTreeSet<usize>> = (0..blocks.len()).map(|n| BTreeSet::from([n])).collect();
    let total: f64 = weights.values().sum::<f64>().max(1e-9);
    let degree = |set: &BTreeSet<usize>| -> f64 {
        let ends = weights
            .iter()
            .map(|(&(a, b), w)| w * f64::from(u8::from(set.contains(&a)) + u8::from(set.contains(&b))));
        ends.sum()
    };
    let is_small = size(blocks, &(0..blocks.len()).collect()) <= MOST;
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        let degrees: Vec<f64> = sets.iter().map(degree).collect();
        for (a, b, shared) in between(&weights, &sets) {
            if size(blocks, &sets[a]) + size(blocks, &sets[b]) > MOST {
                continue;
            }
            let chance = if is_small {
                0.0
            } else {
                degrees[a] * degrees[b] / (2.0 * total)
            };
            let gain = shared - chance;
            if gain > 1e-9 && best.is_none_or(|best| gain > best.0 + 1e-9) {
                best = Some((gain, a, b));
            }
        }
        let Some((_, a, b)) = best else { break };
        let other = sets.remove(b);
        sets[a].extend(other);
    }
    with_their_owners(circuit, blocks, sets)
}

fn size(blocks: &[Block], set: &BTreeSet<usize>) -> usize {
    set.iter().map(|&n| blocks[n].pieces.len()).sum()
}

/// How much two blocks have to do with each other: a net that joins only them counts most.
fn weights(circuit: &Circuit, blocks: &[Block]) -> BTreeMap<(usize, usize), f64> {
    let mut weights = BTreeMap::new();
    for net in (0..circuit.nets.len()).filter(|&net| circuit.nets[net].kind == NetKind::Signal) {
        let on: Vec<usize> = (0..blocks.len()).filter(|&n| blocks[n].nets.contains(&net)).collect();
        for (n, &a) in on.iter().enumerate() {
            for &b in on[n + 1..]
                .iter()
                .filter(|&&b| group(circuit, blocks, a) == group(circuit, blocks, b))
            {
                *weights.entry((a, b)).or_default() += 1.0 / (on.len() - 1) as f64;
            }
        }
    }
    weights
}

fn group<'a>(circuit: &'a Circuit, blocks: &[Block], n: usize) -> Option<&'a str> {
    circuit.pieces[blocks[n].pieces[0]].group.as_deref()
}

/// What each two sets share, where they share anything.
fn between(weights: &BTreeMap<(usize, usize), f64>, sets: &[BTreeSet<usize>]) -> Vec<(usize, usize, f64)> {
    let of = |block: usize| sets.iter().position(|set| set.contains(&block)).unwrap_or(0);
    let mut shared: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for (&(a, b), weight) in weights {
        let (a, b) = (of(a), of(b));
        if a != b {
            *shared.entry((a.min(b), a.max(b))).or_default() += weight;
        }
    }
    shared.into_iter().map(|((a, b), weight)| (a, b, weight)).collect()
}

/// Puts what is only joined to supplies to the part it serves: another unit of the same part, or else the one before it in
/// the request with the same supply.
fn with_their_owners(circuit: &Circuit, blocks: &[Block], sets: Vec<BTreeSet<usize>>) -> Vec<Vec<usize>> {
    let (alone, mut sets): (Vec<_>, Vec<_>) = sets.into_iter().partition(|set| {
        let nets: BTreeSet<usize> = set.iter().flat_map(|&n| blocks[n].nets.iter().copied()).collect();
        let is_shut = |net: usize| (0..blocks.len()).all(|n| set.contains(&n) || !blocks[n].nets.contains(&net));
        let is_free = nets
            .iter()
            .all(|&net| circuit.nets[net].kind != NetKind::Signal || is_shut(net));
        let has_two_ends = |&n: &usize| blocks[n].pieces.iter().all(|&n| circuit.pieces[n].pins.len() <= 2);
        is_free && size(blocks, set) <= SMALL && set.iter().all(has_two_ends)
    });
    let mut left = Vec::new();
    for small in alone {
        let first = small.iter().next().copied().unwrap_or(0);
        match owner(circuit, blocks, &sets, first) {
            Some(set) => sets[set].extend(small),
            None => left.push(small),
        }
    }
    sets.extend(left);
    let mut sets: Vec<Vec<usize>> = sets.into_iter().map(|set| set.into_iter().collect()).collect();
    sets.sort_by_key(|set| set[0]);
    sets
}

fn owner(circuit: &Circuit, blocks: &[Block], sets: &[BTreeSet<usize>], block: usize) -> Option<usize> {
    let first = &circuit.pieces[blocks[block].pieces[0]];
    if let Some(on) = blocks[block].hangs.and_then(|hangs| hangs.on) {
        let is_on = |&n: &usize| blocks[n].pieces.contains(&on);
        if let Some(set) = sets.iter().position(|set| set.iter().any(is_on)) {
            return Some(set);
        }
    }
    let rank = |other: usize| {
        let pieces = blocks[other].pieces.iter().map(|&n| &circuit.pieces[n]);
        let is_same = pieces.clone().any(|piece| piece.reference == first.reference);
        let mut shared = blocks[other].nets.intersection(&blocks[block].nets);
        let serves = shared.any(|&net| circuit.nets[net].kind == NetKind::Supply);
        let pins = pieces.map(|piece| piece.pins.len()).max().unwrap_or(0);
        // One that comes before it is nearer than one that comes after.
        let far = if other < block {
            block - other
        } else {
            blocks.len() + other - block
        };
        let fits = group(circuit, blocks, other) == group(circuit, blocks, block);
        (fits && (is_same || serves)).then_some((!is_same, pins <= 2, far))
    };
    let all = sets
        .iter()
        .enumerate()
        .flat_map(|(set, blocks)| blocks.iter().map(move |&other| (set, other)));
    let ranked = all.filter_map(|(set, other)| Some((rank(other)?, set)));
    ranked.min().map(|(_, set)| set)
}
