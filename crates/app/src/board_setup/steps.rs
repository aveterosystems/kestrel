//! Undo and redo without leaving a page.

use ecad_edit::{Command, NetEdit, StackEdit};
use gpui::{Context, Window};

use super::SetupPage;
use crate::{
    editing::relayer::{ADD_LAYERS, REMOVE_LAYERS, SET_STACKUP},
    overlays::OverlayContent,
    workspace::Workspace,
};

impl Workspace {
    /// Undo and redo while a page is open whose changes are steps of their own. They keep to those, as others happen
    /// out of sight behind it. True when they were for the page.
    pub(crate) fn step_on_page(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.shows_setup() {
            return false;
        }
        let Some((what, own)) = own_steps(self.setup_page) else {
            return false;
        };
        // A menu that is open over the page was opened for the board as it is.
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
        if next.is_some_and(|next| own.contains(&next)) {
            self.run_step(id == "undo", cx);
        } else {
            self.flash(format!("No {what} change to {id}."), cx);
        }
        true
    }
}

/// What a page changes, and the names of the steps it makes.
fn own_steps(page: SetupPage) -> Option<(&'static str, Vec<&'static str>)> {
    let net = |edit| Command::Nets(edit).name();
    match page {
        SetupPage::Stack => Some((
            "layer stack",
            vec![
                Command::Stack(StackEdit::Start).name(),
                ADD_LAYERS,
                REMOVE_LAYERS,
                SET_STACKUP,
            ],
        )),
        SetupPage::Classes => Some((
            "net class",
            vec![
                net(NetEdit::AddClass(Box::default())),
                net(NetEdit::RemoveClass("".into())),
                net(NetEdit::Class(Box::default())),
            ],
        )),
        _ => None,
    }
}
