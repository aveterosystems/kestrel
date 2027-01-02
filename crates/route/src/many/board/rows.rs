//! Places as rows of them, in order and apart from each other, so that each is gone over once and the memory from one end
//! to the other.

use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::many) struct Rows(Vec<Range<usize>>);

impl Rows {
    /// From rows in any order that may lie over each other.
    pub fn new(mut all: Vec<Range<usize>>) -> Self {
        all.sort_unstable_by_key(|row| row.start);
        all.dedup_by(|next, row| {
            let goes_on = next.start <= row.end;
            if goes_on {
                row.end = row.end.max(next.end);
            }
            goes_on
        });
        Self(all)
    }

    pub fn iter(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.0.iter().cloned()
    }

    /// What of them is in none of the others.
    pub fn without(self, others: &Self) -> Self {
        if others.0.is_empty() {
            return self;
        }
        let mut left = Vec::new();
        let mut first = 0;
        for row in self.0 {
            while others.0.get(first).is_some_and(|other| other.end <= row.start) {
                first += 1;
            }
            let mut from = row.start;
            for other in others.0[first..].iter().take_while(|other| other.start < row.end) {
                if from < other.start {
                    left.push(from..other.start);
                }
                from = other.end;
            }
            if from < row.end {
                left.push(from..row.end);
            }
        }
        Self(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_joined_and_cut_as_their_places_would_be() {
        let of = |all: &[(usize, usize)]| Rows::new(all.iter().map(|&(from, to)| from..to).collect());
        assert_eq!(
            of(&[(20, 25), (1, 4), (3, 9), (9, 10), (2, 3)]),
            of(&[(1, 10), (20, 25)])
        );
        // From all ways that three rows can lie to two others.
        let some = |seed: usize, count: usize| -> Vec<(usize, usize)> {
            let row = |n: usize| {
                let from = (seed * (7 + 4 * n) + n * 5) % 23;
                (from, from + 1 + (seed / (n + 1)) % 6)
            };
            (0..count).map(row).collect()
        };
        for seed in 0..500 {
            let (all, others) = (some(seed, 3), some(seed * 3 + 1, 2));
            let is_in = |rows: &[(usize, usize)], at: usize| rows.iter().any(|&(from, to)| (from..to).contains(&at));
            let left: Vec<usize> = of(&all).without(&of(&others)).iter().flatten().collect();
            let wanted: Vec<usize> = (0..40).filter(|&at| is_in(&all, at) && !is_in(&others, at)).collect();
            assert_eq!(left, wanted, "{all:?} without {others:?}");
        }
    }
}
