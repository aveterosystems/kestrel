//! Following the work from another thread, and stopping it.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// How far the files are, and the way to stop them. Share it with the thread that shows it.
#[derive(Debug, Default)]
pub struct Progress {
    stopped: AtomicBool,
    done: AtomicUsize,
    all: AtomicUsize,
}

impl Progress {
    /// Makes the work end soon. Nothing is written then.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        let all = self.all.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / all as f32
    }

    /// Adds steps to the work. Whoever shares it with others says how many steps they have before any of them begins,
    /// so that the fraction never goes back.
    pub fn begin(&self, steps: usize) {
        self.all.fetch_add(steps, Ordering::Relaxed);
    }

    /// One step is done.
    pub fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
}
