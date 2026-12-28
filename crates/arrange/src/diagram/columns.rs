//! Which box stands beside which. The one that most signals meet at stands in the middle, those that feed it at its
//! left and those that it feeds at its right, and further ones beyond those that they belong to.

use std::collections::BTreeSet;

use ecad_model::PortShape;

use super::signals::Signals;

/// The boxes in columns. The middle one is column 0, and those at its left have numbers below that.
#[derive(Clone, Debug, Default)]
pub(super) struct Columns {
    /// By the places of the boxes.
    pub column: Vec<i32>,
    /// The boxes that stand beyond each, from the top on.
    pub beyond: Vec<Vec<usize>>,
    /// The box in the middle of each group of boxes that share signals.
    pub middles: Vec<usize>,
    /// Boxes that share none.
    pub single: Vec<usize>,
}

/// How much worse a signal is that runs from right to left than two sides that differ by one pin.
const BACKWARDS: i32 = 2;

pub(super) fn columns(signals: &Signals) -> Columns {
    let shared = shared(signals);
    let count = signals.boxes.len();
    let strength = |one: usize| shared[one].iter().sum::<i32>();
    let mut columns = Columns {
        column: vec![0; count],
        beyond: vec![Vec::new(); count],
        ..Columns::default()
    };
    let mut left: BTreeSet<usize> = (0..count).filter(|&one| strength(one) > 0).collect();
    columns.single = (0..count).filter(|one| !left.contains(one)).collect();
    // The first of the strongest, as `max_by_key` would take the last.
    while let Some(middle) = left.iter().copied().rev().max_by_key(|&one| strength(one)) {
        left.remove(&middle);
        columns.middles.push(middle);
        let near: Vec<usize> = left.iter().copied().filter(|&one| shared[middle][one] > 0).collect();
        left.retain(|one| !near.contains(one));
        let (before, after) = sides(signals, middle, near, &shared);
        for (side, step) in [(before, -1), (after, 1)] {
            grow(&mut columns, &mut left, &shared, middle, side, step);
        }
    }
    columns
}

/// How many signals each two boxes share.
fn shared(signals: &Signals) -> Vec<Vec<i32>> {
    let count = signals.boxes.len();
    let mut shared = vec![vec![0; count]; count];
    for signal in &signals.all {
        let on: BTreeSet<usize> = signal.ends.iter().map(|end| end.on).collect();
        for &one in &on {
            for &other in on.iter().filter(|&&other| other != one) {
                shared[one][other] += 1;
            }
        }
    }
    shared
}

/// Shares out the neighbours of the middle: its inputs at the left as far as both sides stay about as high.
fn sides(signals: &Signals, middle: usize, mut near: Vec<usize>, shared: &[Vec<i32>]) -> (Vec<usize>, Vec<usize>) {
    let feeds = |one: usize| -> i32 {
        let both = signals.all.iter().filter_map(|signal| {
            let shape = |on: usize| signal.ends.iter().find(|end| end.on == on).map(|end| end.shape);
            Some((shape(one)?, shape(middle)?))
        });
        let ways = both.map(|(here, there)| match (here, there) {
            (PortShape::Output, _) => 1,
            (_, PortShape::Output) => -1,
            _ => 0,
        });
        ways.sum()
    };
    near.sort_by_key(|&one| (-feeds(one), one));
    // What a box takes of its side, with its name and the room to the next.
    let height = |all: &[usize]| all.iter().map(|&one| shared[middle][one] + 4).sum::<i32>();
    let cost = |split: usize| {
        let (before, after) = near.split_at(split);
        let backwards = before.iter().map(|&one| (-feeds(one)).max(0)).sum::<i32>()
            + after.iter().map(|&one| feeds(one).max(0)).sum::<i32>();
        (height(before) - height(after)).abs() + BACKWARDS * backwards
    };
    let split = (0..=near.len()).min_by_key(|&split| cost(split)).unwrap_or(0);
    let mut after = near.split_off(split);
    near.sort_unstable();
    after.sort_unstable();
    (near, after)
}

/// Puts boxes on one side of the middle, and what only they lead to beyond them.
fn grow(
    columns: &mut Columns,
    left: &mut BTreeSet<usize>,
    shared: &[Vec<i32>],
    middle: usize,
    side: Vec<usize>,
    step: i32,
) {
    for &one in &side {
        columns.column[one] = step;
    }
    let mut last = side.clone();
    columns.beyond[middle].extend(side);
    while !last.is_empty() {
        let next: Vec<usize> = left.iter().copied().collect();
        let next = next.into_iter().filter_map(|one| {
            let before = last.iter().copied().rev().max_by_key(|&other| shared[one][other])?;
            (shared[one][before] > 0).then_some((one, before))
        });
        let next: Vec<(usize, usize)> = next.collect();
        for &(one, before) in &next {
            left.remove(&one);
            columns.column[one] = columns.column[before] + step;
            columns.beyond[before].push(one);
        }
        last = next.into_iter().map(|(one, _)| one).collect();
    }
}
