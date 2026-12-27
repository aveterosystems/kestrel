//! Telling how far the work is, from several threads.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Error, Watch};

pub(super) struct Steps<'a> {
    watch: Watch<'a>,
    done: AtomicUsize,
    of: usize,
}

impl<'a> Steps<'a> {
    pub fn new(watch: Watch<'a>, of: usize) -> Self {
        Self {
            watch,
            done: AtomicUsize::new(0),
            of,
        }
    }

    pub fn finish(&self) {
        self.watch.tell(self.of, self.of);
    }

    /// Goes on, unless somebody wants it to stop.
    pub fn step(&self, by: usize) -> Result<(), Error> {
        self.watch.check()?;
        let done = self.done.fetch_add(by, Ordering::Relaxed) + by;
        self.watch.tell(done.min(self.of.saturating_sub(1)), self.of);
        Ok(())
    }
}
