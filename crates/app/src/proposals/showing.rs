//! Having a look at a proposal. It is put on the board and the sheets as a step, so that everything shows it: the
//! drawings, the tables and the checks. That step is taken back before anything else happens to the design.

use std::sync::Arc;

use ecad_edit::{
    History,
    schematic::{self, Change, Outcome},
};
use ecad_render::Mark;
use gpui::Context;

use super::{
    Shown,
    differs::differs,
    marks::{on_board, on_sheets},
};
use crate::{
    design::Design,
    workspace::{Selection, View, Workspace},
};

/// Why nothing can be changed while a proposal is on show.
pub(crate) const TRYING: &str = "This is a proposal. Accept it, or go back to Now, to edit.";

/// What the step is called in the history once it is accepted.
pub(crate) const STEP: &str = "Assistant's changes";

impl Workspace {
    pub(crate) fn has_proposal(&self) -> bool {
        self.proposals.open.is_some()
    }

    /// Whether the design on show is the proposed one.
    pub(crate) fn is_trying(&self) -> bool {
        self.proposals.open.as_ref().is_some_and(|open| open.shown.is_some())
    }

    /// The steps of the user's own board, whatever is on show.
    pub(crate) fn own_history(&self) -> &History {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        shown.map_or(self.editing.history(), |shown| &shown.history)
    }

    /// The same of the schematic.
    pub(crate) fn own_sheets(&self) -> &schematic::History {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        shown.map_or(self.drafting.history(), |shown| &shown.sheets)
    }

    /// Whether the design is still the one the proposal was made for.
    pub(crate) fn proposal_fits(&self) -> bool {
        let now = Some(self.state_of_design());
        let open = self.proposals.open.as_ref();
        open.is_some_and(|open| open.shown.is_some() || open.state == now)
    }

    /// The states of the board and the schematic, as their histories count them.
    pub(super) fn state_of_design(&self) -> (u64, u64) {
        (self.editing.history().version(), self.drafting.history().version())
    }

    /// Whether the proposal changes the board, and whether it changes the schematic.
    fn proposal_is_on(&self) -> (bool, bool) {
        let open = self.proposals.open.as_ref();
        open.map_or((false, false), |open| {
            (!open.commands.is_empty() || open.whole.is_some(), open.sheets.is_some())
        })
    }

    /// Whether a drawing, the board or the schematic, looks other with the proposal than without.
    pub(crate) fn proposal_shows_on(&self, board: bool) -> bool {
        let (on_board, on_sheets) = self.proposal_is_on();
        if board { on_board } else { on_sheets }
    }

    /// Shows the design with the proposal, or as it is.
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
            return self.flash("The design has changed since this was proposed.", cx);
        }
        let Some(open) = &self.proposals.open else {
            return;
        };
        let (commands, whole, proposed) = (open.commands.clone(), open.whole.clone(), open.sheets.clone());
        let made = open.made.clone();
        self.tool = "select";
        let (history, sheets) = (self.editing.history().clone(), self.drafting.history().clone());
        let selection = self.selection.clone();
        let mut marks = vec![];
        let (files, shows) = (self.editing.files(), self.board_shows.clone());
        let mut before = None;
        self.use_made(made);
        if let Some(whole) = whole {
            before = Some(self.design.clone());
            let begins = self.design.scene.outline.is_empty();
            self.begin_board(cx);
            self.go_to_whole(&whole.design, &whole.names, STEP, cx);
            if begins {
                let outline = self.design.scene.outline;
                self.update_board(cx, |b| b.eye.show(outline));
            }
            let change = differs(history.board(), &self.design.board);
            marks = on_board(history.board(), &self.design.board, &change);
        } else if !commands.is_empty() {
            before = self.begin_board(cx);
            let Some(change) = self.edit_as(&commands, STEP, cx) else {
                if let Some(design) = before {
                    self.go_to_board(design, history, cx);
                }
                return self.use_made(Default::default());
            };
            marks = on_board(history.board(), &self.design.board, &change);
        }
        let mut sheet_marks = vec![];
        if let Some(schematic) = proposed {
            let change = Change::between(sheets.schematic(), &schematic);
            let outcome = Outcome {
                schematic,
                change: change.clone(),
                locked: vec![],
            };
            self.draft_as_one(&[outcome], STEP, cx);
            sheet_marks = on_sheets(sheets.schematic(), &self.design, &change);
        }
        // What is new was selected, which would dim all that is around it.
        self.selection = Selection::Nothing;
        if let Some(open) = &mut self.proposals.open {
            open.shown = Some(Shown {
                before,
                files,
                shows,
                history,
                sheets,
                selection,
                marks,
                sheet_marks,
            });
        }
        self.see_proposal(cx);
    }

    /// Begins with the empty board of the project's file if there is no other, and gives the design from before.
    fn begin_board(&mut self, cx: &mut Context<Self>) -> Option<Arc<Design>> {
        let begun = Arc::new(self.design.begun()?);
        let history = History::new(begun.board.clone());
        let was = self.design.clone();
        self.go_to_board(begun, history, cx);
        Some(was)
    }

    /// Goes to a view and a sheet that has something of it.
    fn see_proposal(&mut self, cx: &mut Context<Self>) {
        match (self.view, self.proposal_is_on()) {
            (View::Board, (false, true)) => self.set_view(View::Schematic, cx),
            (View::Schematic, (true, false)) => self.set_view(View::Board, cx),
            _ => {}
        }
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        let sheets = shown.map_or(vec![], |shown| shown.sheet_marks.iter().map(|mark| mark.0).collect());
        if let Some(first) = sheets.first().filter(|_| !sheets.contains(&self.sheet)) {
            self.set_sheet(*first, cx);
        }
    }

    fn stop_trying(&mut self, cx: &mut Context<Self>) {
        let shown = self.proposals.open.as_mut().and_then(|open| open.shown.take());
        if let Some(shown) = shown {
            if self.watched().is_none() {
                self.drop_films(cx);
            }
            self.put_back(cx);
            match shown.before {
                None => {
                    self.go_back_to(shown.history, cx);
                    self.go_back_to_draft(shown.sheets, cx);
                }
                Some(design) if design.has_board => {
                    self.go_back_to_draft(shown.sheets, cx);
                    self.leave_whole(&design, shown.history, shown.files, cx);
                    self.board_shows = shown.shows;
                }
                Some(design) => {
                    self.go_back_to_draft(shown.sheets, cx);
                    self.editing.forget_files(shown.files);
                    self.go_to_board(design, shown.history, cx);
                }
            }
            self.selection = shown.selection;
            // Last, as the design from before that was kept has them as well.
            self.use_made(Default::default());
        }
    }

    /// Round everything that the proposal on show changes.
    pub(crate) fn proposal_marks(&self) -> Vec<Mark> {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        shown.map_or(vec![], |shown| shown.marks.clone())
    }

    /// The same on the sheet on show.
    pub(crate) fn proposal_sheet_marks(&self) -> Vec<Mark> {
        let shown = self.proposals.open.as_ref().and_then(|open| open.shown.as_ref());
        let marks = shown.into_iter().flat_map(|shown| &shown.sheet_marks);
        marks
            .filter(|(sheet, _)| *sheet == self.sheet)
            .map(|(_, mark)| mark.clone())
            .collect()
    }
}
