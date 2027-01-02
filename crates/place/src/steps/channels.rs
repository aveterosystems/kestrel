//! Circuits that are there several times, found by what joins their parts alone. A schematic doesn't always say so with a
//! sheet or a frame for each.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::*;

use crate::scene::Unit;
use crate::steps::alike::sets;
use crate::steps::floor_plan::Alike;

/// A net with more parts than this joins circuits to each other, as a supply does, and not the parts of one.
const MOST_ON_A_NET: usize = 8;
/// A larger circuit is no channel but half of a board.
const MOST_PARTS: usize = 40;

/// The sets of at least so many circuits of loose parts that are the same, inside and in what leads out of them.
pub(crate) fn channels(board: &Board, units: &[Unit], least: usize) -> Vec<Alike> {
    let mut loose = loose(board, units, least);
    let mut found = Vec::new();
    // The largest ones first. Then nets that a few channels share are left out as well.
    for most in (2..=MOST_ON_A_NET).rev() {
        for set in sets(board, circuits(board, &loose, most)) {
            let outside = |circuit: &Vec<u32>| leads_out(board, circuit);
            let first = outside(&set[0]);
            let same: Alike = set.into_iter().filter(|circuit| outside(circuit) == first).collect();
            if same.len() >= least {
                loose.retain(|part| !same.iter().any(|circuit| circuit.contains(part)));
                found.push(same);
            }
        }
    }
    found
}

/// The parts that go anywhere, of kinds that there are enough of.
fn loose(board: &Board, units: &[Unit], least: usize) -> Vec<u32> {
    let library = |part: u32| &*board.footprints[part as usize].library;
    let free = units
        .iter()
        .filter(|unit| unit.moves && unit.parts.len() == 1)
        .map(|unit| unit.parts[0]);
    let mut kinds: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    free.for_each(|part| kinds.entry(library(part)).or_default().push(part));
    kinds
        .into_values()
        .filter(|parts| parts.len() >= least)
        .flatten()
        .collect()
}

/// The groups that nets with no more than so many of these parts join.
fn circuits(board: &Board, parts: &[u32], most: usize) -> Vec<Vec<u32>> {
    let mut on: BTreeMap<NetId, BTreeSet<u32>> = BTreeMap::new();
    for &part in parts {
        for net in nets(board, part) {
            on.entry(net).or_default().insert(part);
        }
    }
    on.retain(|_, parts| parts.len() <= most);
    let mut left: BTreeSet<u32> = parts.iter().copied().collect();
    let mut circuits = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut circuit = vec![first];
        let mut next = 0;
        while let Some(&part) = circuit.get(next) {
            let beside = nets(board, part).filter_map(|net| on.get(&net)).flatten();
            circuit.extend(beside.filter(|other| left.remove(other)));
            next += 1;
        }
        if (2..=MOST_PARTS).contains(&circuit.len()) {
            circuits.push(circuit);
        }
    }
    circuits
}

fn nets(board: &Board, part: u32) -> impl Iterator<Item = NetId> + '_ {
    let pads = board.footprints[part as usize].pads.iter();
    pads.map(|pad| pad.net).filter(|net| *net != NetId::NONE)
}

/// Which pads of a circuit are on a net with a part elsewhere, by the places of the part and the pad in their lists.
fn leads_out(board: &Board, circuit: &[u32]) -> Vec<(usize, usize)> {
    let others = (0..board.footprints.len() as u32).filter(|part| !circuit.contains(part));
    let elsewhere: BTreeSet<NetId> = others.flat_map(|part| nets(board, part)).collect();
    let pads = circuit.iter().enumerate().flat_map(|(n, &part)| {
        let pads = board.footprints[part as usize].pads.iter().enumerate();
        pads.map(move |(pad, at)| ((n, pad), at.net))
    });
    pads.filter(|(_, net)| elsewhere.contains(net))
        .map(|(at, _)| at)
        .collect()
}
