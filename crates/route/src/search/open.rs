//! The ways still to be tried.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::shape::Way;

/// A way that has not been looked at yet, from a place that was reached.
#[derive(Clone, Copy, Debug)]
pub(super) struct Try {
    /// The least that a whole route through it can cost.
    pub promise: f64,
    /// What it costs to its end.
    pub cost: f64,
    /// The place it starts at, as a number in the list of those reached.
    pub from: u32,
    pub way: Way,
    pub is_last: bool,
}

/// Gives the most promising first, and of equals the one that came first.
#[derive(Default)]
pub(super) struct Open {
    heap: BinaryHeap<Waiting>,
    count: u32,
}

struct Waiting(Try, u32);

impl Open {
    pub fn push(&mut self, new: Try) {
        self.count += 1;
        self.heap.push(Waiting(new, self.count));
    }

    pub fn pop(&mut self) -> Option<Try> {
        self.heap.pop().map(|waiting| waiting.0)
    }
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        let by_promise = other.0.promise.total_cmp(&self.0.promise);
        by_promise.then_with(|| other.1.cmp(&self.1))
    }
}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Waiting {}
