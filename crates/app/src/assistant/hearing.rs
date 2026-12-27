//! What comes back from Claude Code and the tools, put into the conversation, and the clock that runs while it works.

use std::{sync::Arc, time::Duration, time::Instant};

use ecad_assist::Event;
use gpui::Context;

use super::{
    Account, Assistant,
    asking::Heard,
    conversation::{State, What},
    tools::Known,
};
use crate::{layout::Panel, workspace::Workspace};

/// How often is looked whether text is due, a second has gone by, or stopping takes too long.
const BEAT: Duration = Duration::from_millis(100);
/// After so long without an answer to Stop, the program is ended.
const PATIENCE: Duration = Duration::from_secs(10);

impl Workspace {
    pub(super) fn hear_from_agent(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        // A tool may still be ending after the user stopped the answer.
        let may_end =
            self.assistant.talk.is_busy() || matches!(&heard, Heard::Step(_, state) if *state != State::Running);
        self.assistant.hear(heard, now);
        if may_end && !self.assistant.talk.is_busy() && !self.has_proposal() {
            self.offer_draft(cx);
        }
        self.show_what_is_new(now, cx);
    }

    /// Looks after the time while there is work: once a second for the one that is shown, and no oftener.
    pub(super) fn keep_time(&mut self, cx: &mut Context<Self>) {
        self.assistant.clock = Some(cx.spawn(async move |this, cx| {
            let mut beats = 0u32;
            loop {
                cx.background_executor().timer(BEAT).await;
                beats += 1;
                let goes_on = this.update(cx, |this, cx| this.beat(beats, cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn beat(&mut self, beats: u32, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        if self.assistant.is_deaf(now) {
            self.end_agent_by_force(cx);
        }
        if self.assistant.talk.release(now) {
            self.show_what_is_new(now, cx);
        } else if beats.is_multiple_of(10) && self.settings.layout.is_seen(Panel::Assistant) {
            cx.notify();
        }
        self.assistant.talk.is_busy()
    }

    /// Something in the conversation has come or grown.
    pub(crate) fn show_what_is_new(&mut self, now: Instant, cx: &mut Context<Self>) {
        let scroll = self.scroll("assistant");
        self.assistant.talk.release(now);
        self.assistant.read_names();
        self.assistant.following.grown(&scroll);
        cx.notify();
    }

    /// It didn't react to Stop, so it isn't waited for any more.
    fn end_agent_by_force(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let assistant = &mut self.assistant;
        assistant.agent = None;
        assistant.talk.end(State::Stopped, now);
        assistant.talk.abandon();
        let words = "Claude Code didn't stop by itself, so it was closed. Your next question starts it again.";
        assistant.talk.note(What::Notice(words.to_owned()));
        self.offer_draft(cx);
        self.show_what_is_new(now, cx);
    }
}

impl Assistant {
    pub(super) fn hear(&mut self, heard: Heard, now: Instant) {
        match heard {
            Heard::Step(step, state) => self.talk.step(step, state),
            Heard::Agent(event) => self.hear_event(event, now),
        }
    }

    fn hear_event(&mut self, event: Event, now: Instant) {
        let talk = &mut self.talk;
        match event {
            Event::Phase(phase) => talk.enter(phase),
            Event::Taken(sent) => talk.taken(&sent, now),
            Event::Dropped(sent) => talk.dropped(&sent, now),
            Event::Thought(more) => talk.think(&more, now),
            Event::Words(more) => talk.answer(&more, now),
            Event::Paragraph => talk.paragraph(now),
            Event::Done { is_stopped } => talk.end(if is_stopped { State::Stopped } else { State::Done }, now),
            Event::SignedOut => {
                let account = std::mem::take(&mut self.account);
                self.account = match account {
                    Account::SignedIn(program) => Account::SignedOut(program),
                    other => other,
                };
                self.agent = None;
                talk.end(State::Failed, now);
                talk.abandon();
            }
            Event::Failed(why) => {
                talk.end(State::Failed, now);
                talk.note(What::Failure(why));
            }
            Event::Ended(why) => self.end_with(why, now),
        }
    }

    /// The program is gone.
    fn end_with(&mut self, said: String, now: Instant) {
        self.agent = None;
        if !self.talk.is_busy() {
            return;
        }
        let is_stopping = self.talk.is_stopping();
        self.talk
            .end(if is_stopping { State::Stopped } else { State::Failed }, now);
        self.talk.abandon();
        if !is_stopping {
            let said = if said.is_empty() {
                said
            } else {
                format!(" It said: {said}")
            };
            let why = format!("Claude Code stopped before it answered.{said}");
            self.talk.note(What::Failure(why));
        }
    }

    /// Whether it was told to stop and doesn't react.
    fn is_deaf(&self, now: Instant) -> bool {
        let since = self.talk.run.as_ref().and_then(|run| run.stopping);
        since.is_some_and(|since| now.duration_since(since) >= PATIENCE)
    }

    fn read_names(&mut self) {
        let known = self.known();
        self.talk
            .read(|name, is_marked| known.as_ref().is_some_and(|known| known.is_name(name, is_marked)));
    }

    /// What the tools read for the question on its way.
    pub(super) fn known(&self) -> Option<Arc<Known>> {
        self.known.lock().ok().and_then(|known| known.clone())
    }
}
