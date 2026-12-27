//! Updating the board from its schematic, or the schematic from its board: what differs is listed, and what the user
//! accepts is done as one step.
//!
//! What differs is up to `ecad_check`, and what an accepted change does to the board or the schematic up to
//! `ecad_update`. Both directions share the window and its list.
//!
//! - `look`: finding what differs, in the background, and opening the window
//! - `review`: the list, and what of it is accepted
//! - `view`: the window; `lines`: the lines of its list
//! - `show`: showing the chosen change on the board and on its sheet
//! - `make`: making the accepted changes
//! - `watch`: noticing that another program has changed the schematic, and offering an update

mod lines;
mod look;
mod make;
mod review;
mod show;
#[cfg(test)]
pub(crate) mod tests;
mod view;
mod watch;

use std::sync::Arc;

use ecad_check::parity::{Change, Difference, Match};
use gpui::Task;

use crate::design::sheet_files::SheetFiles;
pub(crate) use look::library_footprints;
use review::Review;

/// An update of the board, from looking for what differs to making the changes.
#[derive(Default)]
pub(crate) struct BoardUpdate {
    /// The schematic is updated from the board, and not the other way.
    toward_schematic: bool,
    /// Parts go by their references, and not by the symbols that they are linked to.
    by_reference: bool,
    /// What the window lists. It stays until the next look.
    review: Option<Review>,
    /// Looks for what differs, or works out the changes.
    working: Option<Task<()>>,
    /// Looks at the files of the schematic now and then.
    watching: Option<Task<()>>,
    /// The schematic was changed by another program, and the board is not as it has things now.
    is_offered: bool,
    /// What differed already when the design was opened. That alone is no change of the schematic.
    differed: Vec<Difference>,
    /// Works that out. Opening another design ends it.
    noting: Option<Task<()>>,
    /// The files as they were when the user was told that another program changed them as well.
    told: Option<Arc<SheetFiles>>,
    /// The files as they were when they could not be read again. Once is enough, until they change the next time.
    unread: Option<Arc<SheetFiles>>,
}

impl BoardUpdate {
    /// What the window says when nothing differs.
    fn matches(&self) -> &'static str {
        match self.toward_schematic {
            true => "The schematic already matches the board.",
            false => "The board already matches the schematic.",
        }
    }

    pub(crate) fn matching(&self) -> Match {
        if self.by_reference {
            Match::References
        } else {
            Match::Links
        }
    }

    /// Whether something differs that did not when the design was opened, and that updating the board puts right.
    /// Numbers of symbols and footprints may have shifted since then, so what is to be done to which part decides.
    fn has_new(&self, differences: &[Difference]) -> bool {
        let known = |d: &Difference| {
            let same = |was: &Difference| was.reference == d.reference && was.change == d.change;
            self.differed.iter().any(same)
        };
        let is_for_board = |d: &Difference| !matches!(d.change, Change::MissingPad { .. } | Change::OddFootprint(_));
        differences.iter().any(|d| is_for_board(d) && !known(d))
    }
}
