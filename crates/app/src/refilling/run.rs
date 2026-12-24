//! Starting and stopping, and taking over new copper.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use async_channel::Receiver;
use ecad_edit::{Change, Item};
use gpui::{AppContext, Context, Task};

use super::{
    Along, Running, Wanted,
    work::{self, Base, Refilled},
};
use crate::{background::in_background, workspace::Workspace};

const FAULT: &str = "There is a fault in this program.";

impl Workspace {
    /// Forgets the copper of the design that was open. What still runs stops.
    pub(crate) fn forget_refilling(&mut self, cx: &mut Context<Self>) {
        let old = std::mem::take(&mut self.refilling);
        // A large board takes a while to let go of.
        cx.background_spawn(async move { drop(old.base) }).detach();
    }

    /// Fills areas because someone asked for it.
    pub(crate) fn refill(&mut self, wanted: Wanted, cx: &mut Context<Self>) {
        self.refilling.failed = None;
        self.refilling.wants(wanted);
        self.refill_next(cx);
        cx.notify();
    }

    /// Starts over after a change of the board, and fills the areas by itself if that is wanted.
    pub(crate) fn refill_changes(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        let by_itself = self.settings.refill && self.refilling.failed.is_none();
        let is_old = self.areas_are_old();
        let refilling = &mut self.refilling;
        refilling.running = refilling.running.take().filter(|running| running.makes_base);
        match &mut refilling.wanted {
            // An undo has brought the right copper back.
            Some(Wanted::Old) if !is_old => refilling.wants_nothing(),
            Some(Wanted::Chosen(items)) => {
                let follow = |&item: &Item| changes.iter().try_fold(item, |item, change| change.follow(item));
                *items = items.iter().filter_map(follow).collect();
            }
            None if is_old && by_itself => refilling.wants(Wanted::Old),
            _ => {}
        }
        self.refill_next(cx);
    }

    /// Leaves out what someone asked for before they went back a step, as it would take the way forward again.
    pub(crate) fn drop_asked_refill(&mut self) {
        if self
            .refilling
            .wanted
            .as_ref()
            .is_some_and(|wanted| *wanted != Wanted::Old)
        {
            self.refilling.wants_nothing();
        }
    }

    /// Stops filling, and leaves the areas as they are.
    pub(crate) fn stop_refilling(&mut self, cx: &mut Context<Self>) {
        self.refilling.running = None;
        self.nothing_to_refill(cx);
    }

    /// Turns filling after each edit on or off.
    pub(crate) fn switch_refilling(&mut self, cx: &mut Context<Self>) {
        self.settings.refill = !self.settings.refill;
        self.save_settings_soon(cx);
        if self.settings.refill {
            self.refilling.failed = None;
            self.refill_changes(&[], cx);
        } else if self.refilling.wanted == Some(Wanted::Old) {
            self.stop_refilling(cx);
        }
    }

    /// Whether areas are being filled, or will be in a moment.
    pub(crate) fn will_refill(&self) -> bool {
        self.refilling.wanted.is_some()
    }

    /// Closed as soon as nothing is to be filled any more. `None` when that is so now.
    pub(crate) fn until_refilled(&self) -> Option<Receiver<()>> {
        self.refilling.settled.as_ref().map(|(_, closed)| closed.clone())
    }

    /// Does the next thing there is to do, if nothing is being done. Before the first edit that is to work out what
    /// it can go on from, so that the copper follows it at once.
    pub(crate) fn refill_next(&mut self, cx: &mut Context<Self>) {
        let refilling = &self.refilling;
        let is_wanted = refilling.wanted.is_some();
        if refilling.running.is_some() || refilling.failed.is_some() || !self.has_areas() {
            return if is_wanted && !self.has_areas() {
                self.nothing_to_refill(cx)
            };
        }
        match (refilling.base.clone(), refilling.wanted.clone()) {
            // The board would change under what is carried. It is filled when that has landed.
            (Some(base), Some(wanted)) if self.editing.carried.is_none() => self.fill_again(base, wanted, cx),
            (None, _) if is_wanted || self.settings.refill => self.fill_first(cx),
            _ => {}
        }
    }

    fn fill_first(&mut self, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_fill() {
            return self.not_filled(why, cx);
        }
        let Ok(settings) = self.design.demands.board.clone() else {
            return;
        };
        let along = Arc::<Along>::default();
        let (board, watched) = (self.editing.history().filled_for().clone(), along.clone());
        let made = in_background(move || work::first(board, &settings, &watched), cx);
        let task = cx.spawn(async move |this, cx| {
            let made = made.await.unwrap_or(Err(FAULT.to_owned()));
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.refilling.running = None;
                match made {
                    Ok(base) => {
                        this.refilling.base = base.map(Arc::new);
                        this.refill_next(cx);
                    }
                    Err(why) => this.not_filled(why, cx),
                }
            });
        });
        self.refill_begun(along, true, task, cx);
    }

    fn fill_again(&mut self, base: Arc<Base>, wanted: Wanted, cx: &mut Context<Self>) {
        let along = Arc::<Along>::default();
        let (board, watched) = (self.editing.history().board().clone(), along.clone());
        let version = self.editing.history().version();
        let made = in_background(move || work::again(&base, &board, &wanted, &watched), cx);
        let task = cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.refilling.running = None;
                match made {
                    Some(Some(made)) => this.filled_again(made, version, cx),
                    Some(None) => this.refill_next(cx),
                    None => this.not_filled(FAULT.to_owned(), cx),
                }
            });
        });
        self.refill_begun(along, false, task, cx);
    }

    /// Notes that work is on its way, and shows how far it is now and then.
    fn refill_begun(&mut self, along: Arc<Along>, makes_base: bool, task: Task<()>, cx: &mut Context<Self>) {
        let watched = along.clone();
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let percent = Some(watched.percent.load(Ordering::Relaxed));
                let shown = this.update(cx, |this, cx| {
                    if let Some(running) = &mut this.refilling.running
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
        self.refilling.running = Some(Running {
            along,
            makes_base,
            percent: None,
            _tasks: [task, watch],
        });
    }

    /// Takes over new copper, unless the board has moved on. What was worked out is good to go on from either way.
    fn filled_again(&mut self, made: Refilled, version: u64, cx: &mut Context<Self>) {
        let last = self.refilling.base.replace(Arc::new(made.base));
        cx.background_spawn(async move { drop(last) }).detach();
        if self.editing.carried.is_some() || self.editing.history().version() != version {
            return self.refill_next(cx);
        }
        let is_step = self
            .refilling
            .wanted
            .as_ref()
            .is_some_and(|wanted| *wanted != Wanted::Old);
        self.refilling.wants_nothing();
        let is_other = self.take_copper(made.board, is_step.then_some(made.is_whole), cx);
        if is_step {
            let note = if is_other {
                "Copper areas refilled."
            } else {
                "These areas are up to date."
            };
            self.flash(note, cx);
        }
        // Only some were asked for, or there was nothing new. Then nobody else says that this is over.
        self.refill_changes(&[], cx);
        self.board_settled(cx);
        cx.notify();
    }

    fn not_filled(&mut self, why: String, cx: &mut Context<Self>) {
        // Nobody has to know before there is something to fill.
        if self.will_refill() {
            self.flash(format!("Copper areas are not filled. {why}"), cx);
        }
        self.refilling.failed = Some(why);
        self.nothing_to_refill(cx);
    }

    fn nothing_to_refill(&mut self, cx: &mut Context<Self>) {
        self.refilling.wants_nothing();
        self.board_settled(cx);
        cx.notify();
    }
}
