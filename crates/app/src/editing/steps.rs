//! Making a change, undoing it, and taking everything else along.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_edit::{Change, Command, Error, History, Item, Outcome};
use ecad_model::Board;
use gpui::{Context, ScrollStrategy};

use crate::{
    design::{Design, facts::Facts},
    proposals::TRYING,
    workspace::{Selection, Workspace},
};

/// How long after an arrow key another one is still part of the same step.
const PAUSE: Duration = Duration::from_secs(1);

impl Workspace {
    /// Carries out a command as one step. Says why if it cannot be done, and what stayed because it is locked.
    /// `None` when nothing came of it.
    pub(crate) fn edit(&mut self, command: &Command, cx: &mut Context<Self>) -> Option<Change> {
        if self.refuses_to_edit(cx) {
            return None;
        }
        let outcome = self.editing.history.apply(command);
        self.edited(outcome, cx)
    }

    /// Carries out several commands as one step, each on the board after the one before.
    pub(crate) fn edit_all(&mut self, commands: &[Command], cx: &mut Context<Self>) -> Option<Change> {
        if let [command] = commands {
            return self.edit(command, cx);
        }
        self.edit_as(commands, commands.last()?.name(), cx)
    }

    /// Carries out several commands as one step called `name`.
    pub(crate) fn edit_as(
        &mut self,
        commands: &[Command],
        name: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<Change> {
        if self.refuses_to_edit(cx) {
            return None;
        }
        let mut outcomes: Vec<Outcome> = Vec::new();
        for command in commands {
            let board = outcomes.last().map_or(self.editing.history.board(), |last| &last.board);
            match command.on(board) {
                Ok(outcome) => outcomes.push(outcome),
                Err(why) => {
                    self.flash(why.to_string(), cx);
                    return None;
                }
            }
        }
        let change = self.editing.history.apply_as_one(&outcomes, name);
        self.changed(&change, cx);
        Some(change)
    }

    /// Carries out a command as one step called `name`, so that it can be told apart in the history.
    pub(crate) fn edit_named(&mut self, command: &Command, name: &'static str, cx: &mut Context<Self>) {
        self.edit_as(std::slice::from_ref(command), name, cx);
    }

    /// Whether the board on show is not the user's own yet, and says so.
    pub(super) fn refuses_to_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let is_trying = self.is_trying();
        if is_trying {
            self.flash(TRYING, cx);
        }
        is_trying
    }

    /// Has the next change begin a step of its own, however soon it comes.
    pub(crate) fn end_nudging(&mut self) {
        self.editing.nudged = None;
    }

    /// The same for one press of an arrow key, or a slider on its way. Several, one soon after the other, are one step.
    pub(crate) fn edit_by_key(&mut self, command: &Command, cx: &mut Context<Self>) {
        if self.refuses_to_edit(cx) {
            return;
        }
        let now = cx.background_executor().now();
        let history = &mut self.editing.history;
        let is_more = |&(version, at): &(u64, Instant)| version == history.version() && now - at < PAUSE;
        let outcome = if self.editing.nudged.as_ref().is_some_and(is_more) {
            history.apply_more(command)
        } else {
            history.apply(command)
        };
        self.editing.nudged = Some((history.version(), now));
        self.edited(outcome, cx);
    }

    fn edited(&mut self, outcome: Result<Outcome, Error>, cx: &mut Context<Self>) -> Option<Change> {
        let outcome = match outcome {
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

    /// Undoes the last step, or does the last one that was undone again.
    pub(crate) fn run_step(&mut self, back: bool, cx: &mut Context<Self>) {
        self.put_back(cx);
        // That a proposal is on show is no step of the user's.
        if self.is_trying() {
            return self.show_proposal(false, cx);
        }
        self.toast = None;
        if back { self.undo(cx) } else { self.redo(cx) }
    }

    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        self.drop_asked_refill();
        if self.goes_to_other_layers(self.editing.history.depth().saturating_sub(1), cx) {
            return;
        }
        if let Some(change) = self.editing.history.undo() {
            self.changed(&change, cx);
        }
    }

    pub(crate) fn redo(&mut self, cx: &mut Context<Self>) {
        self.drop_asked_refill();
        if self.goes_to_other_layers(self.editing.history.depth() + 1, cx) {
            return;
        }
        if let Some(change) = self.editing.history.redo() {
            self.changed(&change, cx);
        }
    }

    /// Undoes or redoes until so many steps are done.
    pub(crate) fn go_to_step(&mut self, step: usize, cx: &mut Context<Self>) {
        if self.sheet_active() {
            return self.go_to_draft(step, cx);
        }
        self.put_back(cx);
        self.show_proposal(false, cx);
        self.drop_asked_refill();
        if self.goes_to_other_layers(step, cx) {
            return;
        }
        let changes = self.editing.history.go_to(step);
        self.all_changed(&changes, cx);
    }

    /// Goes back to the board of an earlier state of the history, and forgets all that was done since.
    pub(crate) fn go_back_to(&mut self, history: History, cx: &mut Context<Self>) {
        let changes = self.editing.history.go_to(history.depth());
        self.editing.history = history;
        self.all_changed(&changes, cx);
    }

    pub(super) fn changed(&mut self, change: &Change, cx: &mut Context<Self>) {
        if !change.is_empty() {
            self.all_changed(std::slice::from_ref(change), cx);
        }
    }

    /// Goes over to the board as the history now has it. Everything that shows the board follows.
    fn all_changed(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        if changes.is_empty() {
            return;
        }
        let was = self.design.facts.clone();
        let routing = self.design.board.net_routing.clone();
        for change in changes {
            let design = self.design.edited(self.editing.history.board().clone(), change);
            self.design = Arc::new(design);
            // What is new or back again is what the change was about.
            self.selection = if change.added.is_empty() {
                self.selection.follow(change)
            } else {
                Selection::of(change.added.iter().copied())
            };
        }
        self.find_groups();
        if changes.iter().any(|change| change.restacked) {
            self.stack_page.restacked();
        }
        if !matches!(self.selection, Selection::Nothing) {
            self.leave_finding(cx);
        }
        if changes.iter().all(Change::is_only_colours) {
            // Nets may show or hide what is still to route.
            if self.design.board.net_routing != routing {
                self.connect_changed(cx);
            }
            return self.recoloured(cx);
        }
        self.pointer.over = None;
        self.board_changed(&was, changes, cx);
        self.refill_changes(changes, cx);
    }

    /// Shows the colours that nets have now. What is worked out from the board still holds.
    fn recoloured(&mut self, cx: &mut Context<Self>) {
        self.routing_keeps_up(self.editing.revision);
        self.editing.revision += 1;
        let depth = self.editing.history.depth();
        self.editing.steps_scroll.scroll_to_item(depth, ScrollStrategy::Nearest);
        self.follow_sheet_style(cx);
        self.keep_recovery(cx);
        cx.notify();
    }

    /// Goes over to the same board with other copper in its areas. That goes with the last change, or is a step of
    /// its own, and then `step` says whether no area is left with old copper. True when any copper is other than it
    /// was. What is selected or pointed at stays so.
    pub(crate) fn take_copper(&mut self, filled: Board, step: Option<bool>, cx: &mut Context<Self>) -> bool {
        let history = &mut self.editing.history;
        let before = history.version();
        let change = match step {
            None => history.follow(filled),
            Some(is_whole) => history.refill(filled, is_whole),
        };
        // The next arrow key goes on with the same step, whose copper this is.
        if let (None, Some((version, _))) = (step, &mut self.editing.nudged)
            && *version == before
        {
            *version = history.version();
        }
        if change.is_empty() {
            return false;
        }
        let was = self.design.facts.clone();
        self.design = Arc::new(self.design.edited(history.board().clone(), &change));
        self.board_changed(&was, &[change], cx);
        true
    }

    /// Takes along everything that is worked out from the board or shows it. `was` are the facts from before.
    fn board_changed(&mut self, was: &Arc<Facts>, changes: &[Change], cx: &mut Context<Self>) {
        self.editing.revision += 1;
        self.editing.version += 1;
        self.editing.since.extend_from_slice(changes);
        self.update_board(cx, |b| changes.iter().for_each(|c| b.changed(c.clone())));
        self.update_board_3d(cx, |s| changes.iter().for_each(|c| s.changed(c)));
        if !Arc::ptr_eq(was, &self.design.facts) {
            self.fill_browser(cx);
        }
        let depth = self.editing.history.depth();
        self.editing.steps_scroll.scroll_to_item(depth, ScrollStrategy::Nearest);
        self.results_are_old(cx);
        if changes.iter().any(|change| change.reclassed || change.recoloured) {
            self.follow_sheet_style(cx);
        }
        self.connect_changed(cx);
        self.patch_board(cx);
        self.catch_up(cx);
        self.keep_recovery(cx);
        self.get_ready_to_route(cx);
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
