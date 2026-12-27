//! What a proposal comes to: the design as it is beside the design as it would be. The checks are ours, and not what the
//! assistant says of them.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ecad_actions::Size;
use ecad_check::drc::Progress;
use ecad_edit::{Command, schematic::Change};
use ecad_model::Schematic;
use ecad_parts::MadeParts;
use ecad_sim::Setup;
use gpui::Context;

use super::{
    Proposal, Whole,
    loaded::{Loaded, Loading},
};
use crate::{
    background::{in_background, on_few_cores},
    checks::{Before, Came, Findings, is_same_layout},
    workspace::Workspace,
};

/// Errors, warnings, and what couldn't be checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Count {
    pub errors: usize,
    pub warnings: usize,
    pub missed: Vec<String>,
}

/// A design, and what each set of its checks found if it has run already.
pub(crate) struct State {
    pub checks: Before,
    pub found: [Option<Count>; 2],
    /// What the solver works with.
    pub setup: Setup,
}

/// Changes to decide on, as whoever made them hands them over.
pub(crate) struct Offer {
    /// What each change came to, in a sentence.
    pub said: Vec<String>,
    pub commands: Vec<Command>,
    /// In place of the commands, where the board gets other copper layers.
    pub whole: Option<Whole>,
    /// Symbols and footprints for the project's library.
    pub made: MadeParts,
    /// New parts whose values hang on a datasheet that wasn't read.
    pub unread: Vec<String>,
    /// The schematic with the changes, if any are to it.
    pub sheets: Option<Schematic>,
    pub now: State,
    pub after: State,
    /// What the board may reach, in °C.
    pub limit: f64,
}

/// What a design is measured by. A half that isn't changed isn't measured.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Figures {
    pub board: Option<(Size, Count)>,
    /// How many parts there are in the schematic.
    pub sheets: Option<(usize, Count)>,
}

impl Figures {
    /// What couldn't be checked.
    pub(super) fn missed(&self) -> Vec<&str> {
        let counts = [
            self.sheets.as_ref().map(|of| &of.1),
            self.board.as_ref().map(|of| &of.1),
        ];
        let missed = counts.into_iter().flatten().flat_map(|count| &count.missed);
        missed.map(String::as_str).collect()
    }
}

/// The checks and the simulation of both boards on their way. They stop when this goes.
pub(super) struct Working {
    progress: [Arc<Progress>; 2],
    stop: Option<Arc<AtomicBool>>,
    _task: gpui::Task<()>,
}

impl Drop for Working {
    fn drop(&mut self) {
        self.progress.iter().for_each(|progress| progress.stop());
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Count {
    pub(crate) fn new(found: &Findings, missed: &[String]) -> Self {
        Self {
            errors: found.errors,
            warnings: found.warnings,
            missed: missed.to_vec(),
        }
    }
}

impl State {
    fn figures(self, on_board: bool, on_sheets: bool) -> Result<Figures, String> {
        let design = self.checks.design();
        let [board, sheets] = self.found;
        let count = |came: Came| came.map(|found| Count::new(&found.0, &found.1));
        let mut figures = Figures::default();
        if on_sheets {
            let found = sheets.map_or_else(|| count(self.checks.run_on_sheets()), Ok)?;
            figures.sheets = Some((design.facts.symbols.len(), found));
        }
        if on_board && !design.has_board {
            // What there is of one was only made up from the schematic.
            figures.board = Some(Default::default());
        } else if on_board {
            let run = || count(self.checks.run_on_board().ok_or("Stopped.")?);
            figures.board = Some((Size::of(&design.board), board.map_or_else(run, Ok)?));
        }
        Ok(figures)
    }
}

impl Workspace {
    /// Puts changes before the user, in place of any that were there.
    pub(crate) fn propose(&mut self, offer: Offer, cx: &mut Context<Self>) {
        // The draft it was is over, so that it can be put on the design.
        let was_watched = self.end_live();
        self.withdraw_proposal(cx);
        let own = self.snapshot();
        let Offer {
            said,
            commands,
            whole,
            made,
            unread,
            sheets,
            now,
            after,
            limit,
        } = offer;
        let state = self.is_design_of(&now).then(|| self.state_of_design());
        let (on_board, on_sheets) = (!commands.is_empty() || whole.is_some(), sheets.is_some());
        let progress = [now.checks.progress.clone(), after.checks.progress.clone()];
        let loading = on_board.then(|| Loading::new(&now, &after, limit)).flatten();
        let stop = loading.as_ref().map(|loading| loading.stop.clone());
        let loaded = on_board.then(|| Loaded::new(loading.as_ref()));
        let work =
            move || on_few_cores(|| Ok([now.figures(on_board, on_sheets)?, after.figures(on_board, on_sheets)?]));
        let figures = in_background(work, cx);
        let task = cx.spawn(async move |this, cx| {
            let figures = figures.await;
            let _ = this.update(cx, |this, cx| {
                let fault = || Err("Couldn't check it (internal error).".to_owned());
                if let Some(open) = &mut this.proposals.open {
                    open.figures = Some(figures.unwrap_or_else(fault));
                }
                this.show_what_is_new(cx.background_executor().now(), cx);
            });
            // The checks are what the user waits for, so this takes its turn after them.
            let Some(loading) = loading else { return };
            let Ok(found) = this.update(cx, |_, cx| in_background(move || on_few_cores(|| loading.run()), cx)) else {
                return;
            };
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let open = this.proposals.open.as_mut();
                if let Some(loaded) = open.and_then(|open| open.loaded.as_mut()) {
                    loaded.came(found);
                }
                this.show_what_is_new(cx.background_executor().now(), cx);
            });
        });
        self.proposals.open = Some(Proposal {
            said,
            commands,
            whole,
            made,
            unread,
            sheets,
            state,
            figures: None,
            loaded,
            shown: None,
        });
        self.proposals._working = Some(Working {
            progress,
            stop,
            _task: task,
        });
        if !self.in_hand() && !self.holds_board() {
            self.show_proposal(true, cx);
        }
        self.film_proposal(was_watched, &own, cx);
        cx.notify();
    }

    fn is_design_of(&self, state: &State) -> bool {
        let was = state.checks.design();
        let is_same_board = !was.has_board || is_same_layout(&was.board, &self.design.board);
        is_same_board && Change::between(&was.schematic, &self.design.schematic).is_empty()
    }

    /// Takes the proposal away. The design is as it was before it.
    pub(crate) fn withdraw_proposal(&mut self, cx: &mut Context<Self>) {
        self.show_proposal(false, cx);
        self.proposals.close();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::{design::Design, example, workspace::tests::open};

    #[gpui::test]
    fn a_board_that_is_not_begun_has_no_errors(cx: &mut TestAppContext) {
        let design = Design {
            has_board: false,
            ..example::design()
        };
        let (view, cx) = open(design, cx);
        let checks = view.read_with(cx, |this, _| this.before());
        let found = [Some(Count::default()), None];
        let setup = Setup::default();
        let state = State { checks, found, setup };
        let figures = state.figures(true, false).unwrap();
        assert_eq!(figures.board, Some(Default::default()));
    }
}
