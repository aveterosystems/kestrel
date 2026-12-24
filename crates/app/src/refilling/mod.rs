//! Filling copper areas again after an edit, so that nobody has to think of it.
//!
//! `ecad-fill` works out the copper, and `ecad-edit` keeps it with the state of the board that it belongs to. This
//! sees to it that the areas are filled whenever something has changed, and that whoever reads the copper waits.
//!
//! - `run`: starting and stopping, and taking over new copper
//! - `work`: the work itself, away from the interface
//! - `standing`: how the areas stand, for the status bar and the checks
//!
//! The tests are among those of `editing`, as they are about what follows an edit.

mod run;
mod standing;
mod work;

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use async_channel::{Receiver, Sender};
use ecad_edit::Item;
use gpui::Task;

use work::Base;

/// The filling of the areas of the board that is open.
#[derive(Default)]
pub(crate) struct Refilling {
    /// What the last fill can be gone on from. `None` until everything has been worked out once.
    base: Option<Arc<Base>>,
    /// What to fill as soon as that can be done. `None` when nothing is to be filled.
    wanted: Option<Wanted>,
    running: Option<Running>,
    /// Why the areas cannot be filled. Nothing is tried again by itself then.
    pub failed: Option<String>,
    /// Someone asked for the checks of the board, which need the new copper.
    pub check_after: bool,
    /// Closed when nothing is to be filled any more, for those that wait for it.
    settled: Option<(Sender<()>, Receiver<()>)>,
}

/// Which areas get new copper.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wanted {
    /// Those whose copper is out of date.
    Old,
    /// All of them, as a step of its own.
    All,
    /// Those chosen and those in footprints that are chosen, as a step of its own.
    Chosen(Vec<Item>),
}

/// Work on its way. It stops when this goes.
struct Running {
    along: Arc<Along>,
    /// It works out what to go on from. That holds whatever is edited meanwhile, so edits do not stop it.
    makes_base: bool,
    /// How far it is, in per cent, as last shown. `None` for the first moment, which is most often the last.
    percent: Option<usize>,
    _tasks: [Task<()>; 2],
}

/// How far some work is, and whether it should stop.
#[derive(Default)]
struct Along {
    stop: AtomicBool,
    percent: AtomicUsize,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.along.stop.store(true, Ordering::Relaxed);
    }
}

impl Refilling {
    fn wants(&mut self, wanted: Wanted) {
        self.wanted = Some(wanted);
        self.settled.get_or_insert_with(|| async_channel::bounded(1));
    }

    fn wants_nothing(&mut self) {
        (self.wanted, self.settled) = (None, None);
    }
}
