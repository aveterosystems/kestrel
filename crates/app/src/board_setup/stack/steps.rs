//! Making a change to the stack, and taking it back without leaving the page.

use ecad_edit::{Command, StackEdit};
use gpui::{Context, Window};

use crate::{
    board_setup::SetupPage,
    editing::relayer::{ADD_LAYERS, REMOVE_LAYERS},
    overlays::OverlayContent,
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn change_stack(&mut self, edit: StackEdit, cx: &mut Context<Self>) {
        // What is on its way with the pointer was worked out for the board as it is.
        self.put_back(cx);
        self.edit(&Command::Stack(edit), cx);
    }

    /// Undo and redo while the page is open. They keep to its own changes, as others happen out of sight behind it.
    /// True when they were for the page.
    pub(crate) fn step_in_stack(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.shows_stack() {
            return false;
        }
        // A menu that is open over the page was opened for the stack as it is.
        while self
            .overlay
            .as_ref()
            .is_some_and(|o| matches!(o.what, OverlayContent::Menu(..)))
        {
            self.close_overlay(window, cx);
        }
        let history = self.editing.history();
        let next = if id == "undo" {
            history.to_undo()
        } else {
            history.to_redo()
        };
        let own = [Command::Stack(StackEdit::Start).name(), ADD_LAYERS, REMOVE_LAYERS];
        if !next.is_some_and(|next| own.contains(&next)) {
            self.flash(format!("There is no change to the layer stack to {id}."), cx);
        } else {
            self.run_step(id == "undo", cx);
        }
        true
    }

    /// Whether the page is open, also under one of its menus.
    fn shows_stack(&self) -> bool {
        self.setup_page == SetupPage::Stack && self.shows_setup()
    }
}
