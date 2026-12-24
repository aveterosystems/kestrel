//! Which footprint stands for which part.
//!
//! Ported from KiCad: pcbnew/drc/drc_test_provider_schematic_parity.cpp and
//! pcbnew/netlist_reader/board_netlist_updater.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Board, Footprint};

use super::{Change, Match, Part};

pub(super) struct Pairs {
    /// For every part, a place in [`Board::footprints`].
    pub of_parts: Vec<Option<usize>>,
    /// The footprints that no part asks for, and what to do with them.
    pub left: Vec<(usize, Change)>,
}

pub(super) fn pair(parts: &[Arc<Part>], board: &Board, by: Match) -> Pairs {
    let mut of_parts = vec![None; parts.len()];
    let mut taken = HashSet::new();
    let mut take = |fits: &dyn Fn(&Footprint) -> Option<usize>| {
        for (at, footprint) in board.footprints.iter().enumerate() {
            let part = fits(footprint).filter(|&p| of_parts[p].is_none());
            if let Some(part) = part.filter(|_| taken.insert(at)) {
                of_parts[part] = Some(at);
            }
        }
    };
    if by == Match::Links {
        let all = parts.iter().enumerate();
        let links: HashMap<&str, usize> = all.flat_map(|(i, p)| p.links.iter().map(move |l| (&**l, i))).collect();
        let linked = |f: &Footprint| links.get(f.path.as_deref()?).copied();
        // Copies of a footprint are linked to one symbol. The one with its reference goes first.
        take(&|f| linked(f).filter(|&p| parts[p].reference == f.reference()));
        take(&linked);
    }
    let mut references: HashMap<&str, usize> = HashMap::new();
    for (i, part) in parts.iter().enumerate() {
        references.entry(&part.reference).or_insert(i);
    }
    take(&|f| references.get(f.reference()).copied());
    let left = left_over(&of_parts, board);
    Pairs { of_parts, left }
}

fn left_over(of_parts: &[Option<usize>], board: &Board) -> Vec<(usize, Change)> {
    let name = |at: usize| board.footprints[at].reference().to_lowercase();
    let used: HashMap<String, usize> = of_parts.iter().flatten().map(|&at| (name(at), at)).collect();
    let taken: HashSet<usize> = used.values().copied().collect();
    let all = board.footprints.iter().enumerate();
    all.filter(|(at, f)| !taken.contains(at) && !f.flags.board_only)
        .map(|(at, _)| match used.get(&name(at)) {
            Some(&other) => (at, Change::RemoveRepeated(other)),
            None => (at, Change::Remove),
        })
        .collect()
}

/// What to change so that a pair is found again by its link and its reference.
pub(super) fn check(part: &Part, footprint: &Footprint, changes: &mut Vec<Change>) {
    if footprint.reference() != part.reference {
        changes.push(Change::Rename(part.reference.clone()));
    }
    let linked = |l: &String| footprint.path.as_deref() == Some(l);
    if let Some(link) = part.links.first().filter(|_| !part.links.iter().any(linked)) {
        changes.push(Change::Link(link.clone()));
    }
}
