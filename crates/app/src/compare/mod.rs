//! Comparing the design with an earlier version of it: a copy in a file, or a version that git keeps. What was added,
//! removed and changed is listed under List, as Altium lists differences, and marked on the board and the sheets in
//! green, red and amber.
//!
//! What counts as the same item, and what changed about it, is up to `ecad_compare`. The comparison follows every
//! edit, as it is between the earlier version and the design as it is now.
//!
//! - `choose`: the popover that picks the earlier version
//! - `work`: reading it and finding what differs, away from the window
//! - `show`: going to one difference; `marks`: the marks on the drawings

mod choose;
mod marks;
mod show;
mod work;

use std::sync::Arc;

use ecad_compare::{Difference, earlier::Revision};
use gpui::Task;

use work::Earlier;

/// The comparison and what leads to it.
#[derive(Default)]
pub(crate) struct Compare {
    pub comparing: Option<Comparing>,
    /// The versions git keeps, newest first, for the popover. `None` until they are known.
    pub revisions: Option<Vec<Revision>>,
    working: Option<Task<()>>,
    /// Goes up with every new list, so the table lists it anew.
    pub made: u32,
}

/// A comparison with one earlier version.
pub(crate) struct Comparing {
    earlier: Arc<Earlier>,
    pub differences: Arc<Vec<Difference>>,
    /// The one looked at, as a place in `differences`.
    pub chosen: Option<usize>,
    /// The design it was made for, as [`crate::workspace::Workspace::compare_state`] says.
    state: (u32, u64, u64),
}

impl Comparing {
    /// What it is compared with, for the user.
    pub(crate) fn against(&self) -> &str {
        &self.earlier.name
    }

    /// The earlier board, where what was removed still is.
    pub(crate) fn before_board(&self) -> Option<&ecad_model::Board> {
        self.earlier.board.as_ref().map(|loaded| &loaded.board)
    }
}
