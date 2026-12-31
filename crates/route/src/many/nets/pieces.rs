//! Which pieces of a net its ways join.

use std::collections::{HashMap, HashSet};

use crate::many::board::grid::Place;
use crate::many::board::pours::Pours;
use crate::many::nets::task::Line;
use crate::many::search::seek::Spots;
use crate::many::search::way::Way;

/// Pieces and ways that hang together, by their places in the line and in the list of ways.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::many) struct Group {
    pub pieces: Vec<usize>,
    pub ways: Vec<usize>,
}

impl Group {
    /// Everywhere in it that a track can start from.
    pub fn spots(&self, line: &Line, ways: &[Way]) -> Spots {
        let of_pieces = self.pieces.iter().flat_map(|&n| line.pieces[n].starts.iter().copied());
        Spots {
            places: of_pieces
                .chain(self.ways.iter().flat_map(|&n| ways[n].places()))
                .collect(),
            pours: self
                .pieces
                .iter()
                .flat_map(|&n| line.pieces[n].pours.iter().copied())
                .collect(),
        }
    }
}

/// The groups with a piece in them, the one with the most pieces first.
pub(in crate::many) fn groups(line: &Line, ways: &[Way], pours: &Pours) -> Vec<Group> {
    let pieces = line.pieces.len();
    let mut sets: Vec<usize> = (0..pieces + ways.len()).collect();
    let on_ways = places_of(ways);
    for (n, way) in ways.iter().enumerate() {
        for end in ends(way) {
            let of_pieces = (0..pieces).filter(|&piece| line.pieces[piece].holds(end, pours));
            let of_ways = on_ways.get(&end).into_iter().flatten().map(|other| pieces + other);
            of_pieces
                .chain(of_ways)
                .for_each(|other| join(&mut sets, pieces + n, other));
        }
    }
    let mut groups: HashMap<usize, Group> = HashMap::new();
    for n in 0..pieces {
        groups.entry(root(&mut sets, n)).or_default().pieces.push(n);
    }
    for n in 0..ways.len() {
        if let Some(group) = groups.get_mut(&root(&mut sets, pieces + n)) {
            group.ways.push(n);
        }
    }
    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by_key(|group| (std::cmp::Reverse(group.pieces.len()), group.pieces.first().copied()));
    groups
}

/// Cuts off the ends of ways that lead to nothing, and drops ways that join nothing.
pub(in crate::many) fn trim(line: &Line, ways: &mut Vec<Way>, pours: &Pours) {
    loop {
        let on_ways = places_of(ways);
        let in_piece = |place: Place| line.pieces.iter().any(|piece| piece.holds(place, pours));
        let is_held = |n: usize, place: Place| {
            in_piece(place)
                || on_ways
                    .get(&place)
                    .is_some_and(|others| others.iter().any(|&other| other != n))
        };
        let mut is_changed = false;
        let kept = ways.iter().enumerate().filter_map(|(n, way)| {
            let first = way.places().position(|place| is_held(n, place))?;
            let last = way.0.len() - 1 - way.places().rev().position(|place| is_held(n, place))?;
            is_changed |= first > 0 || last + 1 < way.0.len();
            (first < last).then(|| Way(way.0[first..=last].to_vec()))
        });
        let kept: Vec<Way> = kept.collect();
        is_changed |= kept.len() < ways.len();
        *ways = kept;
        if !is_changed {
            return;
        }
    }
}

fn ends(way: &Way) -> impl Iterator<Item = Place> {
    let mut places = way.places();
    let first = places.next();
    let last = places.next_back();
    first.into_iter().chain(last)
}

fn places_of(ways: &[Way]) -> HashMap<Place, Vec<usize>> {
    let mut on = HashMap::<_, Vec<usize>>::new();
    for (n, way) in ways.iter().enumerate() {
        let once: HashSet<Place> = way.places().collect();
        once.into_iter().for_each(|place| on.entry(place).or_default().push(n));
    }
    on
}

fn root(sets: &mut [usize], mut n: usize) -> usize {
    while sets[n] != n {
        sets[n] = sets[sets[n]];
        n = sets[n];
    }
    n
}

fn join(sets: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(sets, a), root(sets, b));
    sets[a.max(b)] = a.min(b);
}
