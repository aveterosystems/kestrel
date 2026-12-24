//! What belongs together, as a tree in a list: everything points towards the root of its set.

/// Every thing in a set of its own.
pub(crate) fn apart(count: usize) -> Vec<usize> {
    (0..count).collect()
}

/// The root of the set `i` is in. Shortens the way there for the next to ask.
pub(crate) fn root_of(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}
