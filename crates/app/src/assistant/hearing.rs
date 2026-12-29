//! What comes back from the agent and the tools, put into the conversation, and the clock that runs while it works.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant, SystemTime},
};

use ecad_actions::words::counted;
use ecad_assist::{Event, Failure, Standing};
use gpui::Context;

use super::{
    Account, Assistant, Running,
    asking::Heard,
    conversation::{State, What},
    tools::{Known, Step},
};
use crate::{layout::Panel, workspace::Workspace};

/// How often is looked whether text is due, a second has gone by, or stopping takes too long.
const BEAT: Duration = Duration::from_millis(100);
/// After so long without an answer to Stop, the program is ended.
const PATIENCE: Duration = Duration::from_secs(10);

impl Workspace {
    pub(super) fn hear_from_agent(&mut self, heard: Heard, cx: &mut Context<Self>) {
        if matches!(heard, Heard::Agent(Event::Failed(Failure::Forgotten))) {
            return self.ask_anew(cx);
        }
        // They come many times a second while a long call is written. The clock shows them, once a second.
        if let Heard::Agent(Event::CallGrew(letters)) = heard {
            return self.assistant.talk.prepared(letters);
        }
        if let (Heard::Agent(Event::Model(name)), Some(running)) = (&heard, &self.assistant.agent) {
            let asked = running.choice.clone();
            self.name_model(&asked, name, cx);
        }
        let now = cx.background_executor().now();
        // The draft is put before the user once its models are there as well.
        if matches!(heard, Heard::Agent(Event::Done { is_stopped: false })) && self.assistant.waits_for_models() {
            self.assistant.has_answered = true;
            return self.show_what_is_new(now, cx);
        }
        // A tool may still be ending after the user stopped the answer.
        let may_end =
            self.assistant.talk.is_busy() || matches!(&heard, Heard::Step(_, state) if *state != State::Running);
        match heard {
            Heard::Request(request, reply) => self.hear_request(request, reply, cx),
            // One that comes after the work was stopped is part of what was offered then.
            Heard::Draft(draft) if self.assistant.talk.is_busy() => self.draft_moved(draft, cx),
            Heard::Draft(_) => {}
            Heard::Unlogged(why) => self.flash(format!("Couldn't write the assistant's log: {why}"), cx),
            heard => self.assistant.hear(heard, now),
        }
        if may_end && !self.assistant.talk.is_busy() && !self.has_proposal() {
            self.offer_draft(cx);
        }
        if !self.assistant.talk.is_busy() {
            self.assistant.tell_what_was_not_modelled();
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
                    break;
                }
            }
            // Asking again is offered from the moment a limit has ended.
            if let Ok(Some(rest)) = this.update(cx, |this, _| this.assistant.limit_left()) {
                cx.background_executor().timer(rest).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        }));
    }

    fn beat(&mut self, beats: u32, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        if self.assistant.is_deaf(now) {
            self.end_agent_by_force(cx);
        }
        if self.assistant.has_answered && !self.assistant.waits_for_models() {
            self.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx);
        }
        let changes = self.assistant.documents.changes();
        let is_asked = std::mem::replace(&mut self.assistant.documents_drawn, changes) != changes;
        let is_wanted = self.assistant.documents.is_waiting();
        self.assistant.talk.want_document(is_wanted, now);
        if self.assistant.talk.release(now) || is_asked {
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
        self.keep_conversation(cx);
        cx.notify();
    }

    /// It didn't react to Stop, so it isn't waited for any more.
    fn end_agent_by_force(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let assistant = &mut self.assistant;
        assistant.agent = None;
        assistant.talk.end(State::Stopped, now);
        assistant.talk.abandon();
        let name = assistant.talk.asked.kind.name();
        let words = format!("{name} didn't stop by itself, so it was closed. Your next question starts it again.");
        assistant.talk.note(What::Notice(words));
        self.offer_draft(cx);
        self.show_what_is_new(now, cx);
    }
}

impl Assistant {
    pub(super) fn hear(&mut self, heard: Heard, now: Instant) {
        match heard {
            Heard::Step(step, state) => self.talk.step(step, state),
            Heard::Agent(event) => self.hear_event(event, now),
            // Only the window answers these.
            Heard::Request(..) | Heard::Draft(_) | Heard::Unlogged(_) => {}
        }
    }

    /// Whether 3D models are being made for the draft. While the user looks at a stage they wait themselves.
    fn waits_for_models(&self) -> bool {
        let is_held = self.held.load(Ordering::Relaxed);
        let is_made = |running: &Running| running.makers.is_busy();
        // The last word on a model may still be on its way.
        !is_held && (self.agent.as_ref().is_some_and(is_made) || self.has_answered && self.talk.is_using_tools())
    }

    fn tell_what_was_not_modelled(&mut self) {
        let notes = self.agent.as_ref().map(|running| running.makers.take_notes());
        for note in notes.into_iter().flatten() {
            self.talk.note(What::Notice(note));
        }
    }

    fn hear_event(&mut self, event: Event, now: Instant) {
        // Whatever comes now is about another message, or the end of all.
        self.has_answered = false;
        let talk = &mut self.talk;
        match event {
            Event::Phase(phase) => talk.enter(phase),
            Event::Model(name) => talk.answered_by(name),
            Event::Taken(sent) => talk.taken(&sent, now),
            Event::Dropped(sent) => talk.dropped(&sent, now),
            Event::Thought(more) => talk.think(&more, now),
            Event::Words(more) => talk.answer(&more, now),
            Event::Paragraph => talk.paragraph(now),
            Event::Searches { id, words } => {
                let step = Step::search(&words);
                talk.step(step.clone(), State::Running);
                self.searches.insert(id, step);
            }
            Event::Found { id, addresses } => {
                if let Some(mut step) = self.searches.remove(&id) {
                    step.figure = counted(addresses.len(), "page");
                    step.exchange.answer(&addresses.join("\n"));
                    talk.step(step, State::Done);
                }
                self.documents.found(addresses);
            }
            // Only trials and the log count it.
            Event::Spent(_) => {}
            Event::Calls(tool) => talk.prepare(&tool),
            Event::CallGrew(letters) => talk.prepared(letters),
            Event::Done { is_stopped } => talk.end(if is_stopped { State::Stopped } else { State::Done }, now),
            Event::Failed(why) => {
                talk.end(State::Failed, now);
                self.note_failure(why);
            }
            Event::Ended(_) if !talk.is_busy() => self.agent = None,
            Event::Ended(_) if talk.is_stopping() => {
                self.agent = None;
                talk.end(State::Stopped, now);
                talk.abandon();
            }
            Event::Ended(why) => self.lose_agent(why, now),
        }
    }

    /// There is no program any more that could answer.
    pub(super) fn lose_agent(&mut self, why: Failure, now: Instant) {
        self.agent = None;
        self.talk.end(State::Failed, now);
        self.talk.abandon();
        self.note_failure(why);
    }

    fn note_failure(&mut self, why: Failure) {
        match why {
            Failure::Missing => self.account = Account::Stands(Standing::Missing),
            Failure::SignedOut => self.account.sign_out(),
            // The panel looks how old it is.
            Failure::TooOld => self.account = Account::Unknown,
            _ => {}
        }
        if matches!(why, Failure::Missing | Failure::TooOld | Failure::SignedOut) {
            // One that is started anew knows that it has been mended.
            self.agent = None;
            self.talk.abandon();
        }
        self.talk.note(What::Failure(self.talk.asked.kind, why));
    }

    /// Whether it was told to stop and doesn't react.
    fn is_deaf(&self, now: Instant) -> bool {
        let since = self.talk.run.as_ref().and_then(|run| run.stopping);
        since.is_some_and(|since| now.duration_since(since) >= PATIENCE)
    }

    /// How long a limit still lasts that the last question ran into.
    fn limit_left(&self) -> Option<Duration> {
        match self.talk.items.last().map(|item| &item.what) {
            Some(What::Failure(_, Failure::Limit { ends })) => (*ends)?.duration_since(SystemTime::now()).ok(),
            _ => None,
        }
    }

    pub(super) fn read_names(&mut self) {
        let known = self.known();
        let is_name = |name: &str, is_marked| known.as_ref().is_some_and(|known| known.is_name(name, is_marked));
        let sources = self.documents.sources();
        let sources: Vec<&str> = sources.iter().map(|source| &*source.name).collect();
        self.talk.read(is_name, &sources);
    }

    /// What the tools read for the question on its way.
    pub(super) fn known(&self) -> Option<Arc<Known>> {
        self.known.lock().ok().and_then(|known| known.clone())
    }
}
