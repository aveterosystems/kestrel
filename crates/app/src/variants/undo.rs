//! A change of how parts differ in variants is one step on the board and one on the schematic, so that the two halves
//! never disagree. So is what the assistant did to both. A step back or forward in either view takes the other with it.

use gpui::Context;

use crate::{proposals::STEP, workspace::Workspace};

/// A part made to differ in another way.
pub(crate) const CHANGE: &str = "Change variant";
/// A variant given another name.
pub(crate) const RENAME: &str = "Rename variant";
/// A variant taken away.
pub(crate) const DELETE: &str = "Delete variant";

impl Workspace {
    /// Whether the next step back, or forward, is the same change of variants, or of the assistant, in both histories.
    pub(crate) fn variants_in_both(&self, back: bool) -> bool {
        let (board, sheets) = if back {
            (self.editing.history().to_undo(), self.drafting.history().to_undo())
        } else {
            (self.editing.history().to_redo(), self.drafting.history().to_redo())
        };
        self.design.has_board
            && board == sheets
            && board.is_some_and(|step| [CHANGE, RENAME, DELETE, STEP].contains(&step))
    }

    /// Takes a step back, or forward, in the view on show, and in the other one too when it is the same change of
    /// variants. `on_sheets` is whether the schematic is on show.
    pub(crate) fn step_both(&mut self, back: bool, on_sheets: bool, cx: &mut Context<Self>) {
        // That a proposal is on show is no step of the user's.
        if self.is_trying() {
            return self.show_proposal(false, cx);
        }
        let both = self.variants_in_both(back);
        // The schematic goes first, as a board with other layers is made in the background from the design by then.
        if on_sheets || both {
            if back { self.undo_draft(cx) } else { self.redo_draft(cx) }
        }
        if !on_sheets || both {
            if back { self.undo(cx) } else { self.redo(cx) }
        }
    }
}
