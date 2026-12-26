//! Which class nets are in, and the colours of nets and classes, wherever they can be changed. The project keeps both,
//! so this needs a board.
//!
//! - `colouring`: choosing a colour for nets or for a class
//! - `moving`: which classes nets are in and what puts them there, and moving them to another
//! - `section`: both in the properties of nets

mod colouring;
mod moving;
mod section;
#[cfg(test)]
pub(crate) mod tests;

use ecad_edit::{Change, Command, NetEdit};
use gpui::Context;

use crate::workspace::Workspace;
pub(crate) use colouring::Coloured;

/// Why neither can change, if they cannot.
const NEEDS_BOARD: &str = "Open the project's board to change net classes and colours.";

impl Workspace {
    /// Changes classes or who is in them. `None` when nothing came of it.
    pub(crate) fn change_classes(&mut self, edit: NetEdit, cx: &mut Context<Self>) -> Option<Change> {
        if !self.design.has_board {
            self.flash(NEEDS_BOARD, cx);
            return None;
        }
        // What is on its way with the pointer was worked out for the rules as they are.
        self.put_back(cx);
        self.edit(&Command::Nets(edit), cx)
    }
}
