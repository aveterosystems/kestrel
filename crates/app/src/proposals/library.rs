//! The symbols and footprints of a proposal in the project's library. Their files are written once the proposal is
//! accepted. They go again when it is undone, so that nothing of it is left, and come back when it is redone.

use ecad_model::{Board, Schematic};
use ecad_parts::{MadeParts, Written};
use gpui::Context;

use super::{Proposal, Proposals};
use crate::{design::Design, workspace::Workspace};

/// The parts of a proposal that was accepted.
pub(super) struct Kept {
    made: MadeParts,
    written: Written,
    /// How many steps the board and the schematic had with the one that uses them. `None` where none does.
    depths: [Option<usize>; 2],
    /// What of both was saved last by then. A project on disk may need them once it is saved again.
    saved: [u64; 2],
    /// They are in their files.
    is_there: bool,
}

impl Kept {
    /// Whether a step that uses them was undone, on the board or on the schematic.
    fn is_undone(&self, now: [usize; 2]) -> bool {
        self.depths
            .iter()
            .zip(now)
            .any(|(then, now)| then.is_some_and(|then| now < then))
    }

    /// Whether the design needs the files as they are. One that took the place of a footprint is no longer needed once
    /// its step is undone, though parts have a footprint of that name still.
    fn is_used(&self, design: &Design, now: [usize; 2]) -> bool {
        let is_new = !self.made.all().iter().any(|part| part.replaces);
        let is_used = is_on_board(&self.made, &design.board) || is_on_sheets(&self.made, &design.schematic);
        is_used && (is_new || !self.is_undone(now))
    }
}

impl Proposals {
    /// Forgets the one that is open, but not what came of those before.
    pub(super) fn close(&mut self) {
        (self.open, self._working) = (None, None);
        self.looked_at = Default::default();
    }

    /// The symbols and footprints of the one that is open.
    pub(super) fn made(&self) -> Option<&MadeParts> {
        let made = self.open.as_ref().map(|Proposal { made, .. }| made);
        made.filter(|made| !made.is_empty())
    }
}

fn is_on_board(made: &MadeParts, board: &Board) -> bool {
    let mut parts = board.footprints.iter();
    parts.any(|part| made.find(&part.library, false).is_some())
}

fn is_on_sheets(made: &MadeParts, schematic: &Schematic) -> bool {
    let mut symbols = schematic.sheets.iter().flat_map(|sheet| sheet.symbols.iter());
    symbols.any(|symbol| {
        let footprint = ecad_nets::property(&symbol.properties, "Footprint");
        let has_footprint = footprint.is_some_and(|id| made.find(id, false).is_some());
        has_footprint || made.find(&symbol.id, true).is_some()
    })
}

impl Workspace {
    /// Lets everything that looks into the libraries find these, which are in no file.
    pub(super) fn use_made(&mut self, made: MadeParts) {
        if !(made.is_empty() && self.design.made.is_empty()) {
            std::sync::Arc::make_mut(&mut self.design).use_made(made);
        }
    }

    /// Writes the parts of the proposal on show into the project's library. An error says what is in the way, and then
    /// nothing is written.
    pub(super) fn keep_made_parts(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(made) = self.proposals.made().cloned() else {
            return Ok(());
        };
        let project = &self.design.library.project;
        if !project.is_dir() {
            return Err("New parts need a project with a folder to go to.".into());
        }
        let written = made.write(project, &self.parts.places.folders)?;
        let depths = self.steps_done();
        let is_on = [
            is_on_board(&made, &self.design.board),
            is_on_sheets(&made, &self.design.schematic),
        ];
        // Parts that nothing uses are no part of a step, and stay.
        if is_on.contains(&true) {
            self.proposals.kept.push(Kept {
                made,
                written,
                depths: [0, 1].map(|half| is_on[half].then_some(depths[half])),
                saved: self.saved_last(),
                is_there: true,
            });
        }
        self.read_libraries(cx);
        Ok(())
    }

    fn steps_done(&self) -> [usize; 2] {
        [self.editing.history().depth(), self.drafting.history().depth()]
    }

    fn saved_last(&self) -> [u64; 2] {
        [self.editing.saved(), self.drafting.saved]
    }

    /// Takes the files along after the board or the schematic went back or forward.
    pub(crate) fn library_follows(&mut self, cx: &mut Context<Self>) {
        if self.proposals.kept.is_empty() || self.is_trying() {
            return;
        }
        let (now, saved) = (self.steps_done(), self.saved_last());
        let mut all = std::mem::take(&mut self.proposals.kept);
        let mut failed = None;
        let mut has_changed = false;
        let mut follow = |kept: &mut Kept, to_be_there: bool| {
            let is_used = kept.is_used(&self.design, now);
            let is_due = match to_be_there {
                true => !kept.is_there && is_used,
                false => kept.is_there && !is_used && kept.is_undone(now) && kept.saved == saved,
            };
            if !is_due {
                return true;
            }
            let done = match to_be_there {
                true => kept.written.put_again(),
                false => kept.written.take_back(),
            };
            (kept.is_there, has_changed) = (to_be_there, true);
            // Someone else has changed the files, so they are left to them from here on.
            done.map_err(|why| failed = Some((to_be_there, why))).is_ok()
        };
        // Each was written over the one before.
        all.reverse();
        all.retain_mut(|kept| follow(kept, false));
        all.reverse();
        all.retain_mut(|kept| follow(kept, true));
        self.proposals.kept = all;
        if has_changed {
            self.read_libraries(cx);
        }
        match failed {
            Some((false, why)) => self.flash(format!("The new parts stay in the project's library. {why}"), cx),
            Some((true, why)) => self.flash(format!("Couldn't put the new parts back into the library. {why}"), cx),
            None => {}
        }
    }
}
