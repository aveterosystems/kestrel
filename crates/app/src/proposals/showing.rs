//! Having a look at a proposal on the board. It is put on the board as a step, so that everything shows it: both
//! drawings, the tables and the checks. That step is taken back before anything else happens to the design.

use ecad_edit::{Change, History, Item};
use ecad_model::Board;
use ecad_render::{Mark, Tone};
use gpui::Context;

use super::Shown;
use crate::{
    compare::outline,
    workspace::{Selection, Workspace},
};

/// Why nothing can be changed while a proposal is on show.
pub(crate) const TRYING: &str = "This is a proposal. Accept it, or go back to Now, to edit the board.";

/// So many new things are outlined on any board.
const FEW: usize = 50;

/// What the step is called in the history once it is accepted.
const STEP: &str = "Assistant's changes";

impl Workspace {
    pub(crate) fn has_proposal(&self) -> bool {
        self.proposals.open.is_some()
    }

    /// Whether the board on show is the proposed one.
    pub(crate) fn is_trying(&self) -> bool {
        self.proposals.open.as_ref().is_some_and(|open| open.shown.is_some())
    }

    /// The steps of the user's own board, whatever is on show.
    pub(crate) fn own_history(&self) -> &History {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        shown.map_or(self.editing.history(), |shown| &shown.history)
    }

    /// Whether the board is still the one the proposal was made for.
    pub(crate) fn proposal_fits(&self) -> bool {
        let now = Some(self.editing.history().version());
        let open = self.proposals.open.as_ref();
        open.is_some_and(|open| open.shown.is_some() || open.state == now)
    }

    /// Shows the board with the proposal, or as it is.
    pub(crate) fn show_proposal(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.is_trying() {
            return;
        }
        if on {
            self.try_proposal(cx)
        } else {
            self.stop_trying(cx)
        }
        cx.notify();
    }

    fn try_proposal(&mut self, cx: &mut Context<Self>) {
        self.put_back(cx);
        if !self.proposal_fits() {
            return self.flash("The board has changed since this was proposed.", cx);
        }
        let Some(commands) = self.proposals.open.as_ref().map(|open| open.commands.clone()) else {
            return;
        };
        self.tool = "select";
        let (history, selection) = (self.editing.history().clone(), self.selection.clone());
        let Some(change) = self.edit_as(&commands, STEP, cx) else {
            return;
        };
        let marks = marks(history.board(), &self.design.board, &change);
        // What is new was selected, which would dim all that is around it.
        self.selection = Selection::Nothing;
        if let Some(open) = &mut self.proposals.open {
            open.shown = Some(Shown {
                history,
                selection,
                marks,
            });
        }
    }

    fn stop_trying(&mut self, cx: &mut Context<Self>) {
        let shown = self.proposals.open.as_mut().and_then(|open| open.shown.take());
        if let Some(shown) = shown {
            self.put_back(cx);
            self.go_back_to(shown.history, cx);
            self.selection = shown.selection;
        }
    }

    /// Round everything that the proposal on show changes.
    pub(crate) fn proposal_marks(&self) -> Vec<Mark> {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        shown.map_or(vec![], |shown| shown.marks.clone())
    }
}

/// Green round what is new, amber round what is other, and red where something was. On a board that is mostly new, green
/// would only hide which layer everything is on.
fn marks(before: &Board, after: &Board, change: &Change) -> Vec<Mark> {
    let new = change.added.len();
    let is_mostly_new = new > FEW && 2 * new > after.tracks.len() + after.vias.len();
    let new = if is_mostly_new { &vec![] } else { &change.added };
    // A box round a part says that it has moved, and not that its pads have teardrops now. No part comes or goes in a
    // draft, so their numbers hold.
    let place = |board: &Board, n: u32| board.footprints.get(n as usize).map(|part| (part.place, part.side));
    let stays = |item: &Item| matches!(*item, Item::Footprint(n) if place(before, n) == place(after, n));
    let changed: Vec<Item> = change.changed.iter().filter(|item| !stays(item)).copied().collect();
    let all = [
        (before, &change.removed, Tone::Error),
        (after, &changed, Tone::Changed),
        (after, new, Tone::Added),
    ];
    let round = |(board, items, tone): (_, &Vec<_>, _)| {
        let marks = items.iter().flat_map(move |item| outline(board, *item, tone));
        marks.collect::<Vec<Mark>>()
    };
    all.into_iter().flat_map(round).collect()
}
