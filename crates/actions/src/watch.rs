//! Following an action while it runs, and stopping it.

use std::sync::atomic::{AtomicBool, Ordering};

use ecad_model::Board;
use ecad_route::Progress;

/// For stopping an action and following it from another thread.
#[derive(Clone, Copy, Default)]
pub struct Watch<'a> {
    pub stop: Option<&'a AtomicBool>,
    /// Told how far it is, in a word or two, each time that changes.
    pub so_far: Option<&'a (dyn Fn(String) + Sync)>,
    /// Shown the board now and then as it stands in the middle of the work, by those that take long.
    pub board: Option<&'a (dyn Fn(Board) + Sync)>,
}

impl Watch<'_> {
    pub(crate) fn is_stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }

    pub(crate) fn tell(&self, so_far: String) {
        if let Some(tell) = self.so_far {
            tell(so_far);
        }
    }

    pub(crate) fn show(&self, board: Board) {
        if let Some(show) = self.board {
            show(board);
        }
    }
}

/// Such as "3 in the way", and nothing once none are.
pub(crate) fn routed_so_far(progress: Progress) -> String {
    match progress {
        Progress::Meeting(0) => String::new(),
        Progress::Meeting(nets) => format!("{nets} in the way"),
        Progress::Shortening => "shortening tracks".to_owned(),
        Progress::Checking => "checking clearances".to_owned(),
    }
}
