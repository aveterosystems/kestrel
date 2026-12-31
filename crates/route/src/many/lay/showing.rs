//! Showing the tracks as they stand while they're still being worked on.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::many::bargain::rounds::Net;
use crate::many::board::ground::Ground;
use crate::many::lay::exact::unchecked;
use crate::many::passes::joined;
use crate::route::Laid;
use crate::world::World;

/// Who is shown the tracks as they stand, which may still be in each other's way, and how often at most.
pub struct Viewer<'a> {
    show: &'a (dyn Fn(Laid) + Sync),
    every: Duration,
    last: Mutex<Option<Instant>>,
}

impl<'a> Viewer<'a> {
    pub fn new(every: Duration, show: &'a (dyn Fn(Laid) + Sync)) -> Self {
        Self {
            show,
            every,
            last: Mutex::default(),
        }
    }

    /// Whether it is time to show something again, which then begins anew.
    fn is_due(&self) -> bool {
        let Ok(mut last) = self.last.lock() else { return false };
        let is_due = last.is_none_or(|last| last.elapsed() >= self.every);
        if is_due {
            *last = Some(Instant::now());
        }
        is_due
    }
}

/// The viewer of a pass, and what its tracks come on top of.
#[derive(Clone, Copy)]
pub(in crate::many) struct Showing<'a> {
    pub viewer: &'a Viewer<'a>,
    pub world: &'a World,
    /// What the passes before have laid.
    pub fixed: &'a Laid,
}

impl Showing<'_> {
    pub fn show(&self, ground: &Ground, nets: &[Net]) {
        if self.viewer.is_due() {
            (self.viewer.show)(joined(self.fixed, &unchecked(self.world, ground, nets)));
        }
    }
}
