//! Which item each piece in the lists of a scene is of, so that what has changed since can be left out.

use std::{collections::HashSet, ops::Range};

use rayon::prelude::*;

use crate::board::Item;

/// The item that a piece is of. What is in a footprint is of that footprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Owner(u32);

impl Owner {
    /// The board itself, which no item stands for.
    pub const NONE: Self = Self(0);

    pub fn of(item: Item) -> Self {
        let (kind, number) = match item {
            Item::Track(n) => (1, n),
            Item::Via(n) => (2, n),
            Item::Zone(n) => (3, n),
            Item::Shape(n) => (4, n),
            Item::Text(n) => (5, n),
            Item::Footprint(n)
            | Item::Pad(n, _)
            | Item::PartZone(n, _)
            | Item::Property(n, _)
            | Item::PartText(n, _) => (6, n),
        };
        Self((kind << 29) | (number & ((1 << 29) - 1)))
    }
}

/// The owners of everything in a scene's lists.
#[derive(Default)]
pub(crate) struct Owners {
    pub prims: Vec<Owner>,
    /// Runs of triangle corners.
    pub triangles: Vec<(Range<u32>, Owner)>,
    pub marks: Vec<Owner>,
}

/// Runs of a scene's lists that are not to be drawn, each list in order.
#[derive(Default)]
pub(crate) struct Hidden {
    pub owners: HashSet<Owner>,
    pub prims: Vec<Range<u32>>,
    pub corners: Vec<Range<u32>>,
    pub marks: Vec<Range<u32>>,
}

impl Owners {
    /// Finds all pieces of some items.
    pub fn hide(&self, items: impl IntoIterator<Item = Item>) -> Hidden {
        let owners: HashSet<Owner> = items.into_iter().map(Owner::of).collect();
        let mine = |list: &[Owner]| {
            const PART: usize = 1 << 14;
            let part = |(k, part): (usize, &[Owner])| {
                let first = (k * PART) as u32;
                let on = (first..).zip(part).filter(|(_, o)| owners.contains(o));
                joined(on.map(|(i, _)| i..i + 1))
            };
            let parts: Vec<_> = list.par_chunks(PART).enumerate().map(part).collect();
            joined(parts.into_iter().flatten())
        };
        let triangles = self.triangles.iter().filter(|(_, o)| owners.contains(o));
        Hidden {
            prims: mine(&self.prims),
            corners: joined(triangles.map(|(r, _)| r.clone())),
            marks: mine(&self.marks),
            owners,
        }
    }
}

/// Runs in order, with those that touch made into one.
fn joined(runs: impl Iterator<Item = Range<u32>>) -> Vec<Range<u32>> {
    let mut out: Vec<Range<u32>> = vec![];
    for run in runs.filter(|r| !r.is_empty()) {
        match out.last_mut() {
            Some(last) if last.end == run.start => last.end = run.end,
            _ => out.push(run),
        }
    }
    out
}

/// What is left of some runs without the hidden ones.
pub(crate) fn without(runs: &[Range<u32>], hidden: &[Range<u32>]) -> Vec<Range<u32>> {
    let mut out = vec![];
    for run in runs {
        let mut from = run.start;
        let first = hidden.partition_point(|h| h.end <= run.start);
        for h in hidden[first..].iter().take_while(|h| h.start < run.end) {
            if h.start > from {
                out.push(from..h.start);
            }
            from = h.end;
        }
        if from < run.end {
            out.push(from..run.end);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn what_is_hidden_is_cut_out_of_the_runs() {
        let hidden = [2..4, 6..7, 9..20];
        for (runs, left) in [
            (vec![0..10], vec![0..2, 4..6, 7..9]),
            (vec![2..4], vec![]),
            (vec![3..6, 12..25], vec![4..6, 20..25]),
            (vec![30..31], vec![30..31]),
        ] {
            assert_eq!(without(&runs, &hidden), left);
        }
    }

    #[test]
    fn pieces_of_an_item_are_found_across_parts_of_the_list() {
        let [a, b] = [Owner::of(Item::Track(1)), Owner::of(Item::Pad(1, 5))];
        let mut prims = vec![Owner::NONE; 40_000];
        prims[16_380..16_390].fill(a);
        prims[20_000] = b;
        let owners = Owners {
            prims,
            triangles: vec![(0..3, a), (3..9, a), (9..12, b)],
            marks: vec![],
        };
        let hidden = owners.hide([Item::Track(1)]);
        assert_eq!((hidden.prims, hidden.corners), (vec![16_380..16_390], vec![0..9]));
        assert_eq!(owners.hide([Item::Footprint(1)]).prims, vec![20_000..20_001]);
    }
}
