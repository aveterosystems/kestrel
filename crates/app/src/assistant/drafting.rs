//! Handing the assistant's draft over for the user to decide on, and what comes of that.

use std::{
    sync::{Arc, PoisonError},
    time::Duration,
};

use gpui::Context;

use super::{conversation::What, tools::Workbench};
use crate::{background::in_background, workspace::Workspace};

/// What the agent is told of its draft with the next message.
const ACCEPTED: &str = "The user accepted your draft. It is part of the design now.";
pub(super) const REJECTED: &str = "The user rejected your draft. The design is as it was before it.";

/// How often is looked whether the draft is free.
const LOOK: Duration = Duration::from_millis(100);

impl Workspace {
    /// Puts what was done in the draft before the user, once the assistant is done.
    pub(super) fn offer_draft(&mut self, cx: &mut Context<Self>) {
        let Ok(offer) = self.assistant.bench.try_lock().map(|bench| bench.offer()) else {
            return self.offer_soon(cx);
        };
        match offer {
            Some(offer) => self.propose(offer, cx),
            // A stage that changes nothing, such as the checks, has nothing to be accepted.
            None => {
                self.stop_watching(cx);
                self.assistant.decide_stages(true);
            }
        }
    }

    /// A tool that nobody waits for any more still has the draft, so it is offered once that has ended.
    fn offer_soon(&mut self, cx: &mut Context<Self>) {
        self.assistant.offering = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LOOK).await;
            let _ = this.update(cx, |this, cx| {
                if !this.assistant.talk.is_busy() && !this.has_proposal() {
                    this.offer_draft(cx);
                }
            });
        }));
    }

    /// Notes what the user made of the draft, which is over with that.
    pub(crate) fn draft_decided(&mut self, is_accepted: bool, words: String, cx: &mut Context<Self>) {
        let is_cleared = self
            .assistant
            .bench
            .try_lock()
            .map(|mut bench| *bench = Workbench::default())
            .is_ok();
        if !is_cleared {
            // A tool still works on it for nobody, so the agent starts again with another.
            self.assistant.bench = Arc::default();
            self.assistant.agent = None;
        }
        if let Some(log) = self.assistant.agent.as_ref().and_then(|running| running.log.as_ref()) {
            log.note(&words);
        }
        self.assistant.decided = Some(match is_accepted {
            true => ACCEPTED,
            false => REJECTED,
        });
        if is_accepted {
            // It knows what it did, so it needn't read all of it again.
            self.assistant.asked_about = Some(self.design.clone());
        }
        self.assistant.decide_stages(is_accepted);
        self.assistant.talk.note(What::Notice(words));
        self.show_what_is_new(cx.background_executor().now(), cx);
    }

    /// Makes the draft again on the board as it is now, and puts that before the user.
    pub(crate) fn do_again(&mut self, cx: &mut Context<Self>) {
        self.withdraw_proposal(cx);
        let (bench, known) = (self.assistant.bench.clone(), Arc::new(self.known()));
        let work = move || {
            let mut bench = bench.lock().unwrap_or_else(PoisonError::into_inner);
            bench.reading(&known).map(|_| ())
        };
        let done = in_background(work, cx);
        self.flash("Doing the changes again on the board as it is now.", cx);
        self.assistant.redoing = Some(cx.spawn(async move |this, cx| {
            let done = done.await.unwrap_or_else(|| Err("Internal error.".to_owned()));
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(()) => {
                        this.offer_draft(cx);
                        let scroll = this.scroll("assistant");
                        this.assistant.following.begin(&scroll);
                    }
                    Err(why) => {
                        this.assistant.talk.note(What::Notice(why));
                        this.assistant.decide_stages(false);
                    }
                }
                cx.notify();
            });
        }));
    }
}
