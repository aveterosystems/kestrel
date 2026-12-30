//! Starting and stopping the checks, and taking over what they found.

use std::{sync::Arc, time::Duration};

use ecad_check::drc::{Checked, Progress};
use gpui::{AppContext, Context, Task};

use super::{Running, Set, State, board, finding::Findings, marks::Marked, schematic};
use crate::{
    background::{in_background, on_few_cores},
    workspace::Workspace,
};

const FAULT: &str = "The checks stopped (internal error).";

impl Workspace {
    /// Forgets the checks of the design that was open. Those still running stop.
    pub(crate) fn forget_checks(&mut self, cx: &mut Context<Self>) {
        let old = std::mem::take(&mut self.checks);
        // A large board takes a while to let go of.
        cx.background_spawn(async move { drop(old.checked) }).detach();
    }

    /// Whether there is anything for a set to check.
    pub(crate) fn can_check(&self, set: Set) -> bool {
        match set {
            Set::Board => self.design.has_board,
            Set::Schematic => !self.design.schematic.instances.is_empty(),
        }
    }

    /// Runs both sets on the design that was opened.
    pub(crate) fn check_all(&mut self, cx: &mut Context<Self>) {
        for set in Set::ALL {
            self.run_checks(set, cx);
        }
    }

    /// Runs one set again. What was found before stays until it is done.
    pub(crate) fn run_checks(&mut self, set: Set, cx: &mut Context<Self>) {
        if !self.can_check(set) {
            return;
        }
        if set == Set::Board && self.will_refill() {
            self.refilling.check_after = true;
            return;
        }
        match set {
            // Only what has changed since is checked, if something has and the last run is there to go on from.
            Set::Board if self.has_changed_since() => {
                let last = self.checks.checked.take();
                self.check_board(last, cx);
            }
            Set::Board => self.check_board(None, cx),
            Set::Schematic => self.check_schematic(cx),
        }
        cx.notify();
    }

    /// Whether the board has changed since it was checked.
    pub(crate) fn is_out_of_date(&self, set: Set) -> bool {
        let board = self.checks.board.as_ref().filter(|_| set == Set::Board);
        board.is_some_and(|board| !board::is_same(board, &self.design.board))
    }

    /// Whether the last check of the board would find or accept other things now.
    fn has_changed_since(&self) -> bool {
        let checked = self.checks.board.as_ref();
        let judges_otherwise = checked.is_some_and(|board| board.check_settings != self.design.board.check_settings);
        judges_otherwise || self.is_out_of_date(Set::Board) || self.compares_with_another()
    }

    /// Whether the nets of the schematic were worked out again since the board was compared with it.
    fn compares_with_another(&self) -> bool {
        let compared = self.checks.compared.as_ref();
        compared.is_some_and(|nets| !Arc::ptr_eq(nets, &self.design.nets))
    }

    /// Checks the board again after an edit of it or of its schematic, once its areas are filled again. A run on its way goes on to its end first, and one that was stopped or
    /// failed stays so until someone asks for it.
    pub(crate) fn check_changes(&mut self, cx: &mut Context<Self>) {
        let is_done = matches!(self.checks.of(Set::Board).state, State::Done) && !self.will_refill();
        if is_done && self.has_changed_since() {
            self.run_checks(Set::Board, cx);
        }
    }

    /// Checks the schematic again after an edit, if someone has asked for that before.
    pub(crate) fn check_draft(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.checks.of(Set::Schematic).state, State::Never) {
            self.run_checks(Set::Schematic, cx);
        }
    }

    /// Whether there is anything to go through.
    pub(crate) fn has_findings(&self) -> bool {
        let mut found = self
            .checks
            .sets
            .iter()
            .filter_map(|checking| checking.findings.as_ref());
        found.any(|findings| !findings.all.is_empty())
    }

    pub(crate) fn stop_checks(&mut self, cx: &mut Context<Self>) {
        for set in Set::ALL {
            let checking = self.checks.of_mut(set);
            if checking.is_running() {
                checking.state = State::Stopped;
            }
        }
        cx.notify();
    }

    fn check_board(&mut self, last: Option<Arc<Checked>>, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let progress = Arc::new(Progress::default());
        let settings = match &design.demands.board {
            Ok(settings) => settings.clone(),
            Err(why) => {
                self.checks.of_mut(Set::Board).state = State::Failed(why.clone());
                return;
            }
        };
        let watched = progress.clone();
        let (board, nets) = (design.board.clone(), design.nets.clone());
        let files = self.checks.footprint_files.clone();
        let work = move || {
            // Something else may still be reading the last one, and then all is checked again.
            let last = last.and_then(|last| Arc::try_unwrap(last).ok());
            on_few_cores(|| board::check(&design, &settings, last, &files, &watched))
        };
        let found = in_background(work, cx);
        let task = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                let outcome = match found {
                    Some(outcome) => outcome,
                    None => return this.checks_ended(Set::Board, Err(FAULT.to_owned()), cx),
                };
                this.checks.checked = outcome.checked.map(Arc::new);
                if let Some(found) = outcome.found {
                    (this.checks.board, this.checks.compared) = (Some(board), Some(nets));
                    this.checks_ended(Set::Board, Ok(found), cx);
                    if !this.editing.is_behind() {
                        this.check_changes(cx);
                    }
                }
            });
        });
        self.checks_begun(Set::Board, progress, task, cx);
    }

    fn check_schematic(&mut self, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let settings = match &design.demands.schematic {
            Ok(settings) => settings.clone(),
            Err(why) => {
                self.checks.of_mut(Set::Schematic).state = State::Failed(why.clone());
                return;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            // Two steps, so that stopping after the first saves the second.
            let of = design.clone();
            let Ok(read) = this.update(cx, |_, cx| in_background(move || schematic::libraries(&of), cx)) else {
                return;
            };
            let (libraries, mut missed) = read.await.unwrap_or_else(|| {
                let note = "Couldn't read the libraries (internal error).";
                (None, vec![note.to_owned()])
            });
            missed.extend(schematic::not_built(&design.schematic.check_settings));
            let checked = design.schematic.clone();
            let work = move || schematic::check(&design, &settings, libraries.as_ref());
            let Ok(found) = this.update(cx, |_, cx| in_background(work, cx)) else {
                return;
            };
            let found = found.await.map(|found| (found, std::mem::take(&mut missed)));
            let _ = this.update(cx, |this, cx| {
                if found.is_some() {
                    this.checks.schematic = Some(checked);
                }
                this.checks_ended(Set::Schematic, found.ok_or(FAULT.to_owned()), cx);
            });
        });
        self.checks_begun(Set::Schematic, Arc::default(), task, cx);
    }

    /// Notes that checks are on their way, and shows how far they are now and then.
    fn checks_begun(&mut self, set: Set, progress: Arc<Progress>, task: Task<()>, cx: &mut Context<Self>) {
        let watched = progress.clone();
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                let percent = (watched.fraction() * 100.0) as u32;
                let shown = this.update(cx, |this, cx| {
                    if let State::Running(running) = &mut this.checks.of_mut(set).state
                        && running.percent != percent
                    {
                        running.percent = percent;
                        cx.notify();
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        self.checks.of_mut(set).state = State::Running(Running {
            progress,
            percent: 0,
            _tasks: [task, watch],
        });
    }

    pub(super) fn checks_ended(
        &mut self,
        set: Set,
        found: Result<(Findings, Vec<String>), String>,
        cx: &mut Context<Self>,
    ) {
        let checking = self.checks.of_mut(set);
        let old = checking.findings.clone();
        match found {
            Ok((findings, missed)) => {
                checking.state = State::Done;
                checking.missed = missed;
                checking.findings = Some(Arc::new(findings));
                checking.run += 1;
            }
            Err(why) => checking.state = State::Failed(why),
        }
        self.follow_chosen(set, old, cx);
        if set == Set::Board {
            self.refill_next(cx);
        }
        let found = self
            .checks
            .sets
            .iter()
            .filter_map(|checking| checking.findings.as_ref());
        self.checks.marked = Marked::new(found.flat_map(|findings| &findings.all));
        cx.notify();
    }
}
