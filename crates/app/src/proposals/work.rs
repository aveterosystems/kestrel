//! What a proposal comes to: the board as it is beside the board as it would be. The checks are ours, and not what the
//! assistant says of them.

use std::sync::Arc;

use ecad_actions::Size;
use ecad_check::drc::Progress;
use ecad_edit::Command;
use gpui::Context;

use super::{Proposal, Proposals};
use crate::{
    background::{in_background, on_few_cores},
    checks::{Before, Findings, is_same},
    workspace::Workspace,
};

/// Errors, warnings, and what couldn't be checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Count {
    pub errors: usize,
    pub warnings: usize,
    pub missed: Vec<String>,
}

/// A board, and what its checks found if they have run already.
pub(crate) struct State {
    pub checks: Before,
    pub found: Option<Count>,
}

/// Changes to decide on, as whoever made them hands them over.
pub(crate) struct Offer {
    /// What each change came to, in a sentence.
    pub said: Vec<String>,
    pub commands: Vec<Command>,
    pub now: State,
    pub after: State,
}

/// What one board is measured by.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Figures {
    pub size: Size,
    pub count: Count,
}

/// The checks of both boards on their way. They stop when this goes.
pub(super) struct Working {
    progress: [Arc<Progress>; 2],
    _task: gpui::Task<()>,
}

impl Drop for Working {
    fn drop(&mut self) {
        self.progress.iter().for_each(|progress| progress.stop());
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
    fn figures(self) -> Result<Figures, String> {
        let size = Size::of(&self.checks.design().board);
        let count = match self.found {
            Some(count) => count,
            None => {
                let found = self.checks.run_on_board().ok_or("Stopped.")??;
                Count::new(&found.0, &found.1)
            }
        };
        Ok(Figures { size, count })
    }
}

impl Workspace {
    /// Puts changes before the user, in place of any that were there.
    pub(crate) fn propose(&mut self, offer: Offer, cx: &mut Context<Self>) {
        self.withdraw_proposal(cx);
        let Offer {
            said,
            commands,
            now,
            after,
        } = offer;
        let is_current = is_same(&now.checks.design().board, &self.design.board);
        let state = is_current.then(|| self.editing.history().version());
        let progress = [now.checks.progress.clone(), after.checks.progress.clone()];
        let work = move || on_few_cores(|| Ok([now.figures()?, after.figures()?]));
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
        });
        self.proposals = Proposals {
            open: Some(Proposal {
                said,
                commands,
                state,
                figures: None,
                shown: None,
            }),
            _working: Some(Working { progress, _task: task }),
        };
        if self.can_edit() && !self.in_hand() && !self.holds_board() {
            self.show_proposal(true, cx);
        }
        cx.notify();
    }

    /// Takes the proposal away. The board is as it was before it.
    pub(crate) fn withdraw_proposal(&mut self, cx: &mut Context<Self>) {
        self.show_proposal(false, cx);
        self.proposals = Proposals::default();
        cx.notify();
    }
}
