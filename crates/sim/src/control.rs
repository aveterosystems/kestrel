//! Stopping early, and saying how far along the work is.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::Failure;

/// Handed to a solve so that it can be stopped and followed from another thread.
#[derive(Default)]
pub struct Control<'a> {
    pub stop: Option<&'a AtomicBool>,
    /// Told what is happening, in words for the user.
    pub progress: Option<&'a (dyn Fn(&'static str) + Sync)>,
}

impl Control<'_> {
    pub(crate) fn check(&self) -> Result<(), Failure> {
        match self.stop {
            Some(s) if s.load(Ordering::Relaxed) => Err(Failure::Stopped),
            _ => Ok(()),
        }
    }

    pub(crate) fn now(&self, step: &'static str) -> Result<(), Failure> {
        if let Some(tell) = self.progress {
            tell(step);
        }
        self.check()
    }
}
