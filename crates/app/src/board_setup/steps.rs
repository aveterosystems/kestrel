//! Undo and redo without leaving a page.

use std::sync::Arc;

use ecad_edit::{CheckEdit, Command, NetEdit, StackEdit};
use ecad_model::{SignalChecks, TestPointChecks};
use ecad_rules::NetChange;
use gpui::{Context, Window};

use super::SetupPage;
use crate::{
    checks::Set,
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
        let is_on_sheets = self.setup_page == SetupPage::Severity && self.severities_shown() == Set::Schematic;
        // A menu that is open over the page was opened for the board as it is.
        while self
            .overlay
            .as_ref()
            .is_some_and(|o| matches!(o.what, OverlayContent::Menu(..)))
        {
            self.close_overlay(window, cx);
        }
        let (board, sheets) = (self.editing.history(), self.drafting.history());
        let next = match (id, is_on_sheets) {
            ("undo", false) => board.to_undo(),
            ("undo", true) => sheets.to_undo(),
            (_, false) => board.to_redo(),
            (_, true) => sheets.to_redo(),
        };
        if !next.is_some_and(|next| own.contains(&next)) {
            self.flash(format!("No {what} change to {id}."), cx);
        } else if !is_on_sheets {
            self.run_step(id == "undo", cx);
        } else if id == "undo" {
            self.undo_draft(cx);
        } else {
            self.redo_draft(cx);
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
        SetupPage::Limits => Some(("limit", vec![Command::Limits(Box::default()).name()])),
        SetupPage::Clearances => {
            let rules = Command::NetRules(NetChange {
                custom_rules: None,
                net_routing: Arc::default(),
                notes: vec![],
            });
            Some(("design rule", vec![rules.name()]))
        }
        SetupPage::Signals => Some((
            "signal check",
            vec![Command::SignalChecks(SignalChecks::default()).name()],
        )),
        SetupPage::Testing => Some((
            "test point",
            vec![Command::TestPoints(TestPointChecks::default()).name()],
        )),
        SetupPage::Severity => {
            let set = Command::Checks(CheckEdit::Severity("".into(), None));
            Some(("check severity", vec![set.name()]))
        }
        // Nothing can be changed on these.
        SetupPage::Areas | SetupPage::Pairs => None,
    }
}
