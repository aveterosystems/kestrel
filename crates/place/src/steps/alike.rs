//! Which circuits are the same, part by part. They get one shape, so that whoever knows one of them knows them all.

use std::collections::{BTreeMap, BTreeSet};

use ecad_edit::PartPlace;
use ecad_model::*;

use crate::steps::floor_plan::{Alike, Places};

/// After so many parts that didn't fit, two circuits count as different.
const MOST: usize = 10_000;

/// The circuits in sets of the same ones, each with its parts in the order of the first of its set.
pub(crate) fn sets(board: &Board, circuits: Vec<Vec<u32>>) -> Vec<Alike> {
    let mut sets: Vec<Alike> = Vec::new();
    for parts in circuits {
        let like = |set: &mut Alike| Some(in_order_of(board, &set[0], &parts)?).map(|parts| set.push(parts));
        if sets.iter_mut().find_map(like).is_none() {
            sets.push(vec![parts]);
        }
    }
    sets
}

/// The shape of the first of a set for all of them.
pub(crate) fn copied(shape: &Places, set: &Alike) -> Places {
    let of = |part: u32| shape.iter().find(|place| place.part == part);
    let like = |(&part, &first): (&u32, &u32)| of(first).map(|place| PartPlace { part, ..*place });
    let copies = set.iter().flat_map(|parts| parts.iter().zip(&set[0]).filter_map(like));
    copies.collect()
}

/// `other` in the order that makes it the same as `first`: with the same footprints, joined to each other in the same
/// way. What only leads out of them doesn't count.
fn in_order_of(board: &Board, first: &[u32], other: &[u32]) -> Option<Vec<u32>> {
    let mut matching = Matching {
        board,
        first,
        other,
        inside: [first, other].map(|parts| joined_inside(board, parts)),
        left: MOST,
    };
    let is_alike = first.len() == other.len() && matching.inside[0].len() == matching.inside[1].len();
    is_alike.then(|| matching.go_on(&[], &BTreeMap::new()))?
}

struct Matching<'a> {
    board: &'a Board,
    first: &'a [u32],
    other: &'a [u32],
    inside: [BTreeSet<NetId>; 2],
    left: usize,
}

impl Matching<'_> {
    /// All of `other` in order, after those that are matched already. `nets` says which of its nets is which.
    fn go_on(&mut self, matched: &[u32], nets: &BTreeMap<NetId, NetId>) -> Option<Vec<u32>> {
        let Some(&part) = self.first.get(matched.len()) else {
            return Some(matched.to_vec());
        };
        for &candidate in self.other.iter().filter(|part| !matched.contains(part)) {
            self.left = self.left.checked_sub(1)?;
            if let Some(nets) = self.with(part, candidate, nets)
                && let Some(all) = self.go_on(&[matched, &[candidate]].concat(), &nets)
            {
                return Some(all);
            }
        }
        None
    }

    /// The nets with those of two parts that are to be the same. `None` when they can't be.
    fn with(&self, a: u32, b: u32, nets: &BTreeMap<NetId, NetId>) -> Option<BTreeMap<NetId, NetId>> {
        let [a, b] = [a, b].map(|part| &self.board.footprints[part as usize]);
        if a.library != b.library || a.side != b.side || a.pads.len() != b.pads.len() {
            return None;
        }
        let mut nets = nets.clone();
        for (one, other) in a.pads.iter().zip(&b.pads) {
            let is_inside = self.inside[0].contains(&one.net);
            if (one.at, one.size) != (other.at, other.size) || is_inside != self.inside[1].contains(&other.net) {
                return None;
            }
            let is_new = is_inside && !nets.contains_key(&one.net);
            if is_new && nets.values().any(|net| *net == other.net) {
                return None;
            }
            if is_inside && *nets.entry(one.net).or_insert(other.net) != other.net {
                return None;
            }
        }
        Some(nets)
    }
}

/// The nets that join some parts to each other.
fn joined_inside(board: &Board, parts: &[u32]) -> BTreeSet<NetId> {
    let mut seen: BTreeMap<NetId, u32> = BTreeMap::new();
    let mut inside = BTreeSet::new();
    for &part in parts {
        for pad in board.footprints[part as usize]
            .pads
            .iter()
            .filter(|pad| pad.net != NetId::NONE)
        {
            if *seen.entry(pad.net).or_insert(part) != part {
                inside.insert(pad.net);
            }
        }
    }
    inside
}
