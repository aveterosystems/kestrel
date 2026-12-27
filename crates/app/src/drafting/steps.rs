//! Making a change, undoing it, and taking everything else along.

use std::{sync::Arc, time::Duration};

use ecad_edit::schematic::{Change, Command, Error, History, Outcome, SheetItem};
use gpui::Context;

use crate::{
    checks::standing::capital,
    design::Design,
    workspace::{Selection, Workspace},
};

/// How long after an arrow key another one is still part of the same step.
const PAUSE: Duration = Duration::from_secs(1);

impl Workspace {
    /// Carries out a command on the schematic as one step. Says why if it cannot be done, and what stayed because it
    /// is locked. `None` when nothing came of it.
    pub(crate) fn draft(&mut self, command: &Command, cx: &mut Context<Self>) -> Option<Change> {
        if self.refuses_to_edit(cx) {
            return None;
        }
        let outcome = self.drafting.history.apply(&self.as_seen(command));
        let change = self.drafted(outcome, cx)?;
        self.remember_drawn(command);
        Some(change)
    }

    /// Keeps what several commands led to as one step, each worked out from the schematic of the one before.
    pub(crate) fn draft_as_one(&mut self, outcomes: &[Outcome], name: &'static str, cx: &mut Context<Self>) {
        if self.refuses_to_edit(cx) {
            return;
        }
        let change = self.drafting.history.apply_as_one(outcomes, name);
        self.schematic_edited(&change, cx);
    }

    /// The same for one press of an arrow key, or a slider on its way. Several, one soon after the other, are one step.
    pub(crate) fn draft_by_key(&mut self, command: &Command, cx: &mut Context<Self>) {
        if self.refuses_to_edit(cx) {
            return;
        }
        let now = cx.background_executor().now();
        let is_more = self.drafting.nudged.take().is_some_and(|(version, at, selection)| {
            version == self.drafting.history.version() && now - at < PAUSE && selection == self.selection
        });
        let outcome = if is_more {
            // It goes on from where the last one took it, so that a text can be brought across its symbol, off which
            // it is drawn again each time everything has caught up.
            self.drafting.history.apply_more(command)
        } else {
            let command = self.as_seen(command);
            self.drafting.history.apply(&command)
        };
        self.drafted(outcome, cx);
        self.drafting.nudged = Some((self.drafting.history.version(), now, self.selection.clone()));
    }

    fn drafted(&mut self, outcome: Result<Outcome, Error>, cx: &mut Context<Self>) -> Option<Change> {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(why) => {
                self.flash(why.to_string(), cx);
                return None;
            }
        };
        self.say_what_stayed(&outcome.locked, !outcome.change.is_empty(), cx);
        self.schematic_edited(&outcome.change, cx);
        (!outcome.change.is_empty()).then_some(outcome.change)
    }

    pub(crate) fn undo_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.drafting.history.undo() {
            self.went_through(&change, cx);
        }
    }

    pub(crate) fn redo_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.drafting.history.redo() {
            self.went_through(&change, cx);
        }
    }

    /// Undoes or redoes until so many steps are done.
    pub(crate) fn go_to_draft(&mut self, step: usize, cx: &mut Context<Self>) {
        self.put_back(cx);
        self.show_proposal(false, cx);
        let change = self.drafting.history.go_to(step);
        self.went_through(&change, cx);
    }

    /// Goes back to a history from before some steps, none of which is left.
    pub(crate) fn go_back_to_draft(&mut self, history: History, cx: &mut Context<Self>) {
        let change = Change::between(self.drafting.history.schematic(), history.schematic());
        self.drafting.history = history;
        self.schematic_edited(&change, cx);
    }

    /// After a step back or forward. What was selected stays so, and when it is gone what is back again is selected.
    fn went_through(&mut self, change: &Change, cx: &mut Context<Self>) {
        self.schematic_edited(change, cx);
        if self.selection == Selection::Nothing {
            self.selection = self.selection_of(&change.added);
        }
        self.see_change(change, cx);
    }

    /// Goes to the sheet that a step back or forward was about, if that is not the one on show.
    fn see_change(&mut self, change: &Change, cx: &mut Context<Self>) {
        let instances = &self.design.schematic.instances;
        let shows = |at: usize| {
            instances
                .get(at)
                .is_some_and(|i| change.touched.contains(&(i.sheet as u32)))
        };
        if change.touched.is_empty() || shows(self.sheet) {
            return;
        }
        if let Some(other) = (0..instances.len()).find(|at| shows(*at)) {
            self.set_sheet(other, cx);
        }
    }

    /// Goes over to the schematic as the history now has it. Everything that shows it follows.
    pub(super) fn schematic_edited(&mut self, change: &Change, cx: &mut Context<Self>) {
        if change.is_empty() {
            return;
        }
        if change.is_checks_alone() {
            return self.checks_judged(cx);
        }
        self.skip_films(cx);
        let was = self.design.clone();
        self.design = Arc::new(was.drafted(self.drafting.history.schematic()));
        let instances = &self.design.schematic.instances;
        let now = |at: usize| {
            let path = &was.schematic.instances.get(at)?.path;
            instances.iter().position(|i| i.path == *path)
        };
        if let Selection::Drawn(list) = &self.selection {
            let follow = |&(at, item): &(u32, ecad_nets::Item)| {
                let sheet = was.schematic.instances.get(at as usize)?.sheet as u32;
                let there = change.follow(SheetItem { sheet, item })?;
                Some((now(at as usize)? as u32, there.item))
            };
            self.selection = Selection::on_sheets(list.iter().filter_map(follow).collect());
        }
        self.sheet = now(self.sheet).unwrap_or(0);
        self.pointer.over = None;
        self.drafting.revision += 1;
        self.leave_finding(cx);
        self.search_texts(cx);
        self.show_draft(cx);
        self.keep_recovery(cx);
        self.library_follows(cx);
        self.catch_up_draft(cx);
        cx.notify();
    }

    /// After a step that changed what the project makes of the findings, and nothing on the sheets.
    fn checks_judged(&mut self, cx: &mut Context<Self>) {
        self.design = Arc::new(Design {
            schematic: Arc::new(self.drafting.history.schematic().clone()),
            ..(*self.design).clone()
        });
        let is_behind = self.drafting.is_behind();
        self.drafting.revision += 1;
        if !is_behind {
            // The nets are as they were.
            self.drafting.known = self.drafting.revision;
            self.check_draft(cx);
        }
        self.keep_recovery(cx);
        cx.notify();
    }

    /// Says what stayed where it is because it is locked. `others` did not.
    pub(super) fn say_what_stayed(&mut self, locked: &[SheetItem], others: bool, cx: &mut Context<Self>) {
        let note = match locked {
            [] => return,
            [one] => {
                let stayed = if others { ", so it stayed" } else { "" };
                format!("{} is locked{stayed}.", capital(&self.call(*one)))
            }
            many if others => format!("{} locked things stayed.", many.len()),
            many => format!("All {} are locked.", many.len()),
        };
        self.flash(note, cx);
    }
}
