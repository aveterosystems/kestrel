//! Stopping early, and saying how far along the work is.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Handed to a fill so that it can be stopped and followed from another thread.
#[derive(Default)]
pub struct Control<'a> {
    pub stop: Option<&'a AtomicBool>,
    /// Told how many areas are done and how many there are, one for each layer of each area.
    pub progress: Option<&'a (dyn Fn(usize, usize) + Sync)>,
}

impl Control<'_> {
    pub(crate) fn stopped(&self) -> bool {
        self.stop.is_some_and(|s| s.load(Ordering::Relaxed))
    }
}

/// Counts what is done, from any thread.
pub(crate) struct Progress<'a> {
    control: &'a Control<'a>,
    done: AtomicUsize,
    all: usize,
}

impl<'a> Progress<'a> {
    pub fn new(control: &'a Control<'a>, all: usize) -> Self {
        Self {
            control,
            done: AtomicUsize::new(0),
            all,
        }
    }

    pub fn step(&self) {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(tell) = self.control.progress {
            tell(done, self.all);
        }
    }
}
