//! Making a change to the stack.

use ecad_edit::{Command, StackEdit};
use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    pub(super) fn change_stack(&mut self, edit: StackEdit, cx: &mut Context<Self>) {
        // What is on its way with the pointer was worked out for the board as it is.
        self.put_back(cx);
        self.edit(&Command::Stack(edit), cx);
    }
}
