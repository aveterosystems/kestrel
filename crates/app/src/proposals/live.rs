//! Watching work on the design while it goes on: the assistant's, or an action of the user's own that takes long. Its
//! draft is shown on the drawings as it grows, in place of the design, which stays as it is until the user accepts what
//! came of the draft, or the action is done.

use std::sync::Arc;

use gpui::Context;

use super::showing::TRYING;
use crate::{
    design::Design,
    drawings::film::Snapshot,
    workspace::{View, Workspace},
};

/// Why nothing can be changed while the draft is on show.
const WATCHING: &str = "The assistant is working here. Go back to Now to edit.";

/// The same while an action of the user's own is.
const ACTING: &str = "The board is being worked on. Click the status bar to stop, or go back to Now to edit.";

/// The draft while it is worked on.
#[derive(Default)]
pub(crate) struct Live {
    snapshot: Option<Snapshot>,
    /// The user looks at their own design instead.
    is_left: bool,
    /// Whether the last change was to the board and not to the schematic.
    was_on_board: Option<bool>,
    /// It is what an action of the user's own does, and not the assistant.
    is_own: bool,
}

impl Workspace {
    /// The draft that is on show in place of the design.
    pub(crate) fn watched(&self) -> Option<&Snapshot> {
        self.proposals
            .live
            .snapshot
            .as_ref()
            .filter(|_| !self.proposals.live.is_left)
    }

    /// The design that is drawn: the assistant's draft while that is watched.
    pub(crate) fn drawn_design(&self) -> &Arc<Design> {
        self.watched().map_or(&self.design, |draft| &draft.design)
    }

    /// The place of the sheet on show among those of the design that is drawn.
    pub(crate) fn drawn_sheet(&self) -> usize {
        self.watched()
            .and_then(|draft| self.sheet_in(draft))
            .unwrap_or(self.sheet)
    }

    /// Whether the assistant has a draft that could be watched.
    pub(super) fn is_live(&self) -> bool {
        self.proposals.live.snapshot.is_some()
    }

    /// Why nothing on show can be changed: it isn't the user's own design.
    pub(crate) fn why_locked(&self) -> Option<&'static str> {
        if self.is_trying() {
            return Some(TRYING);
        }
        self.watched().map(|_| match self.proposals.live.is_own {
            true => ACTING,
            false => WATCHING,
        })
    }

    /// Shows the user's own design again. True if a proposal or the draft of one was on show in its place, which is no
    /// step of the user's to undo.
    pub(crate) fn back_to_own(&mut self, cx: &mut Context<Self>) -> bool {
        if self.is_trying() {
            self.show_proposal(false, cx);
            return true;
        }
        let is_watched = self.watched().is_some();
        if is_watched {
            self.watch_draft(false, cx);
        }
        is_watched
    }

    /// How far an action of the user's own has come. The assistant's draft goes before it.
    pub(crate) fn action_moved(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        if !self.is_live() || self.proposals.live.is_own {
            self.draft_moved(Some(snapshot), cx);
            self.proposals.live.is_own = true;
        }
    }

    /// What was last seen of an action of the user's own, which is over. `None` if nobody watched.
    pub(crate) fn end_action(&mut self, cx: &mut Context<Self>) -> Option<Snapshot> {
        let seen = self.watched().filter(|_| self.proposals.live.is_own).cloned();
        if self.proposals.live.is_own {
            self.stop_watching(cx);
        }
        seen
    }

    /// The assistant has changed its draft, or has none any more.
    pub(crate) fn draft_moved(&mut self, snapshot: Option<Snapshot>, cx: &mut Context<Self>) {
        let Some(snapshot) = snapshot else {
            return self.stop_watching(cx);
        };
        let was = self.watched().cloned();
        if was.is_none() && !self.is_live() {
            // Nobody is torn from what they are in the middle of.
            self.proposals.live.is_left = self.in_hand() || self.holds_board();
        }
        self.proposals.live.snapshot = Some(snapshot.clone());
        self.proposals.live.is_own = false;
        if self.proposals.live.is_left {
            return cx.notify();
        }
        self.tool = "select";
        self.film_draft(&was.unwrap_or_else(|| self.snapshot()), &snapshot, cx);
        cx.notify();
    }

    /// Shows a step of the draft, on the drawing it is about.
    fn film_draft(&mut self, was: &Snapshot, now: &Snapshot, cx: &mut Context<Self>) {
        let changes = was.changes_to(now);
        if let Some(at) = self.sheet_to_watch(now, &changes.sheets) {
            self.watch_on(false, cx);
            // One that is only in the draft has no tab to go to.
            let path = &now.design.schematic.instances[at].path;
            let own = self.design.schematic.instances.iter().position(|own| own.path == *path);
            if let Some(own) = own.filter(|own| *own != self.sheet) {
                self.set_sheet(own, cx);
            }
            self.film_sheet(was, now, at, cx);
        }
        if changes.board {
            if changes.sheets.is_empty() {
                self.watch_on(true, cx);
            }
            self.film_board(was, now, cx);
        }
    }

    /// The sheet on show if it is among those that changed, and otherwise the first of those.
    fn sheet_to_watch(&self, now: &Snapshot, changed: &[usize]) -> Option<usize> {
        let instances = &now.design.schematic.instances;
        let is_changed = |at: &usize| changed.contains(&instances[*at].sheet);
        self.sheet_in(now)
            .filter(is_changed)
            .or_else(|| (0..instances.len()).find(is_changed))
    }

    /// The place of the sheet on show among those of a draft.
    fn sheet_in(&self, snapshot: &Snapshot) -> Option<usize> {
        let path = &self.design.schematic.instances.get(self.sheet)?.path;
        snapshot
            .design
            .schematic
            .instances
            .iter()
            .position(|one| one.path == *path)
    }

    /// Goes to the drawing that the work is on, once it goes over to that.
    fn watch_on(&mut self, board: bool, cx: &mut Context<Self>) {
        let is_other = self.proposals.live.was_on_board.replace(board) != Some(board);
        match self.view {
            View::Board | View::Simulate if is_other && !board => self.set_view(View::Schematic, cx),
            View::Schematic | View::Simulate if is_other && board => self.set_view(View::Board, cx),
            _ => {}
        }
    }

    /// Shows a draft as it stands, without what led to it.
    pub(crate) fn watch(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        self.proposals.live.snapshot = Some(snapshot.clone());
        self.proposals.live.is_left = false;
        if snapshot.design.has_board {
            self.film_board(&snapshot, &snapshot, cx);
        }
        self.sheet_watched(cx);
        cx.notify();
    }

    /// Shows the sheet that the user is on as the draft has it.
    pub(crate) fn sheet_watched(&self, cx: &mut Context<Self>) {
        if let Some(snapshot) = self.watched()
            && let Some(at) = self.sheet_in(snapshot)
        {
            self.film_sheet(snapshot, snapshot, at, cx);
        }
    }

    /// Goes back to the user's own design, or to the draft again.
    pub(crate) fn watch_draft(&mut self, on: bool, cx: &mut Context<Self>) {
        match self.proposals.live.snapshot.clone().filter(|_| on) {
            Some(snapshot) => self.watch(snapshot, cx),
            None => {
                self.proposals.live.is_left = true;
                self.drop_films(cx);
                cx.notify();
            }
        }
    }

    /// There is no draft any more, so the user's own design is on show again.
    pub(crate) fn stop_watching(&mut self, cx: &mut Context<Self>) {
        if self.is_live() {
            self.proposals.live = Live::default();
            self.drop_films(cx);
            cx.notify();
        }
    }

    /// Forgets the draft but not its film. True if it was watched until now.
    pub(super) fn end_live(&mut self) -> bool {
        let was_watched = self.watched().is_some();
        self.proposals.live = Live::default();
        was_watched
    }

    /// The draft has become a proposal. Where that is on show, whoever watched sees the rest of what led to it, and
    /// whoever didn't sees how it differs from their `own` design.
    pub(super) fn film_proposal(&mut self, was_watched: bool, own: &Snapshot, cx: &mut Context<Self>) {
        match (self.is_trying(), was_watched) {
            (false, _) => self.drop_films(cx),
            (true, true) => self.finish_films(cx),
            (true, false) => self.film_from(own, cx),
        }
    }
}
