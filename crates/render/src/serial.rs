//! Telling one scene from another. A place in memory will not do, as the next scene may lie where one that is gone
//! was.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// A number that nothing else in this run of the program has. It is never 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Serial(u64);

impl Serial {
    pub(crate) fn new() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Relaxed) + 1)
    }
}
