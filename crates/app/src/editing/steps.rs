//! Making a change, undoing it, and taking everything else along.

use std::sync::Arc;

use ecad_edit::{Change, Command, Item};
use gpui::Context;

use crate::{
    design::Design,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// Carries out a command as one step. Says why if it cannot be done, and what stayed because it is locked.
    /// `None` when nothing came of it.
    pub(crate) fn edit(&mut self, command: &Command, cx: &mut Context<Self>) -> Option<Change> {
        let outcome = match self.editing.history.apply(command) {
            Ok(outcome) => outcome,
            Err(why) => {
                self.flash(why.to_string(), cx);
                return None;
            }
        };
        self.say_locked(&outcome.locked, !outcome.change.is_empty(), cx);
        self.changed(&outcome.change, cx);
        (!outcome.change.is_empty()).then_some(outcome.change)
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.editing.history.undo() {
            self.changed(&change, cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.editing.history.redo() {
            self.changed(&change, cx);
        }
    }

    /// Goes over to the board as the history now has it. Everything that shows the board follows.
    pub(super) fn changed(&mut self, change: &Change, cx: &mut Context<Self>) {
        if change.is_empty() {
            return;
        }
        let design = self.design.edited(self.editing.history.board().clone(), change);
        let lists = !Arc::ptr_eq(&design.facts, &self.design.facts);
        self.design = Arc::new(design);
        // What is new or back again is what the change was about.
        self.selection = if change.added.is_empty() {
            self.selection.follow(change)
        } else {
            Selection::of(change.added.iter().copied())
        };
        self.find_groups();
        self.pointer.over = None;
        self.editing.revision += 1;
        self.editing.version += 1;
        self.editing.since.push(change.clone());
        self.update_board(cx, |b| b.changed(change.clone()));
        self.update_board_3d(cx, |s| s.changed(change));
        if lists {
            self.fill_browser(cx);
        }
        self.results_are_old(cx);
        self.connect_changed(cx);
        self.patch_board(cx);
        self.catch_up(cx);
        self.keep_recovery(cx);
        cx.notify();
    }

    /// Says what stayed where it is because it is locked. `others` did not.
    pub(super) fn say_locked(&mut self, locked: &[Item], others: bool, cx: &mut Context<Self>) {
        let note = match locked {
            [] => return,
            _ if self.is_group() => "This group is locked.".to_owned(),
            [one] => {
                let name = name_of(&self.design, *one);
                let stayed = if others { ", so it stayed" } else { "" };
                format!("{name} is locked{stayed}.")
            }
            many if others => format!("{} locked things stayed.", many.len()),
            many => format!("All {} are locked.", many.len()),
        };
        self.flash(note, cx);
    }
}

/// What to call one thing on the board.
pub(super) fn name_of(design: &Design, item: Item) -> String {
    let name = match item {
        Item::Footprint(n) => return design.board.footprints[n as usize].reference().to_owned(),
        Item::Track(_) => "This track",
        Item::Via(_) => "This via",
        Item::Zone(_) => "This copper area",
        Item::Shape(_) => "This drawing",
        Item::Text(_) | Item::Property(..) => "This text",
    };
    name.to_owned()
}
