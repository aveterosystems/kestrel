//! What happens to the list of items as questions are asked and the program answers.

use std::time::Instant;

use ecad_assist::Phase;

use super::{Item, Message, Paced, Run, State, Talk, What};
use crate::assistant::tools::Step;

impl Talk {
    /// One that is over.
    pub(in crate::assistant) fn of(items: impl Iterator<Item = (State, What)>) -> Self {
        let mut talk = Self::default();
        for (state, what) in items {
            talk.push(state, what);
        }
        talk
    }

    /// Its first question, in one line.
    pub(in crate::assistant) fn title(&self) -> Option<String> {
        self.items.iter().find_map(|item| match &item.what {
            What::Message(message) => Some(message.words.replace('\n', " ")),
            _ => None,
        })
    }

    /// Tells one state of it from another: how many items there have been, how far the answer is shown, and whether more
    /// is on its way.
    pub(in crate::assistant) fn stamp(&self) -> (u64, usize, bool) {
        let shown = self.items.iter().rev().find_map(|item| match &item.what {
            What::Answer(text) => Some(text.words.text.len()),
            _ => None,
        });
        (self.count, shown.unwrap_or(0), self.run.is_some())
    }

    /// Whether something is still to come, be it only for a message that waits.
    pub(in crate::assistant) fn is_busy(&self) -> bool {
        self.run.is_some() || self.items.iter().any(|item| item.state == State::Waiting)
    }

    pub(in crate::assistant) fn is_stopping(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.stopping.is_some())
    }

    /// Whether a tool is still at work.
    pub(in crate::assistant) fn is_using_tools(&self) -> bool {
        let is_at_work = |item: &Item| item.state == State::Running && matches!(item.what, What::Step(_));
        self.items.iter().any(is_at_work)
    }

    /// The user says something. It waits if there is work under way.
    pub(in crate::assistant) fn say(&mut self, words: String, about: Option<String>, sent: String, now: Instant) {
        let is_first = !self.is_busy();
        let message = Message {
            words,
            about,
            sent,
            began: is_first.then_some(now),
            took: None,
            is_steer: false,
            by: Some(self.asked.clone()),
        };
        let state = if is_first { State::Running } else { State::Waiting };
        self.push(state, What::Message(message));
        if is_first {
            self.run = Some(Run::new(Phase::Asked));
            self.bring_plan(self.items.len(), now);
        }
    }

    /// The agent says which model it is that works on what isn't over yet.
    pub(in crate::assistant) fn answered_by(&mut self, model: String) {
        for item in self.items.iter_mut() {
            if let (State::Waiting | State::Running, What::Message(message)) = (item.state, &mut item.what)
                && let Some(by) = &mut message.by
            {
                by.model = Some(model.clone());
            }
        }
        self.asked.model = Some(model);
    }

    /// The program has read a message and works on it. In the middle of other work that goes on from here.
    pub(in crate::assistant) fn taken(&mut self, sent: &str, now: Instant) {
        let is_it = |item: &Item| item.state == State::Waiting && item.is_message(sent);
        let Some(at) = self.items.iter().position(is_it) else {
            return;
        };
        let is_steer = self.run.is_some();
        self.settle();
        self.close(State::Done, now);
        let mut item = self.items.remove(at);
        item.state = State::Running;
        if let What::Message(message) = &mut item.what {
            (message.began, message.is_steer) = (Some(now), is_steer);
        }
        let place = self.end_of_work();
        self.items.insert(place, item);
        self.bring_plan(place + 1, now);
        self.run.get_or_insert_with(|| Run::new(Phase::Asked));
    }

    /// The program won't read a message any more.
    pub(in crate::assistant) fn dropped(&mut self, sent: &str, now: Instant) {
        let is_stopping = self.is_stopping();
        let Some(item) = self.items.iter_mut().find(|item| item.is_message(sent)) else {
            return;
        };
        match item.state {
            State::Waiting => item.state = State::Stopped,
            // It was stopped before it had begun, and says no more about it.
            State::Running if is_stopping => self.end(State::Stopped, now),
            _ => {}
        }
    }

    pub(in crate::assistant) fn enter(&mut self, phase: Phase) {
        if phase == Phase::Thinking {
            self.settle();
        }
        if let Some(run) = &mut self.run {
            (run.phase, run.preparing) = (phase, None);
        }
    }

    pub(in crate::assistant) fn think(&mut self, more: &str, now: Instant) {
        // The rest of what was stopped, which nothing would ever finish.
        if self.run.is_none() {
            return;
        }
        if !matches!(self.running(), Some(What::Thought(_))) {
            self.settle();
            self.add(State::Running, What::Thought(Paced::default()));
        }
        if let Some(What::Thought(text)) = self.running() {
            text.add(more, now);
        }
    }

    /// Adds to the answer that is being given, or begins one.
    pub(in crate::assistant) fn answer(&mut self, more: &str, now: Instant) {
        if self.run.is_none() {
            return;
        }
        if !matches!(self.running(), Some(What::Answer(_))) {
            self.settle();
            self.add(State::Running, What::Answer(Paced::default()));
        }
        if let Some(What::Answer(text)) = self.running() {
            text.add(more, now);
        }
    }

    /// What is said after this begins a new paragraph.
    pub(in crate::assistant) fn paragraph(&mut self, now: Instant) {
        if let Some(What::Answer(text)) = self.running() {
            text.add("\n\n", now);
        }
    }

    /// A tool is used, or is done.
    pub(in crate::assistant) fn step(&mut self, step: Step, state: State) {
        let is_wanted = self.run.is_some() && !self.is_stopping();
        let is_it = |item: &&mut Item| matches!(&item.what, What::Step(old) if old.id == step.id);
        match self.items.iter_mut().rev().find(is_it) {
            Some(item) if item.state == State::Running => (item.state, item.what) = (state, What::Step(step)),
            // The end of one that was stopped, which nobody waits for.
            Some(_) => {}
            None if state == State::Running && is_wanted => {
                self.settle();
                self.add(state, What::Step(step));
            }
            None => {}
        }
    }

    /// The work under way is over. What waits is still to come, unless the program has gone.
    pub(in crate::assistant) fn end(&mut self, state: State, now: Instant) {
        self.settle();
        self.close(state, now);
        self.run = None;
    }

    /// Nobody is there any more to read what waits.
    pub(in crate::assistant) fn abandon(&mut self) {
        for item in self.items.iter_mut().filter(|item| item.state == State::Waiting) {
            item.state = State::Stopped;
        }
    }

    /// Something of ours goes after the work, before what waits.
    pub(in crate::assistant) fn note(&mut self, what: What) {
        self.add(State::Done, what);
    }

    /// Takes a message out again with all that came of it, to ask it anew.
    pub(in crate::assistant) fn take_back(&mut self, id: u64) -> Option<String> {
        let at = self.items.iter().position(|item| item.id == id)?;
        let What::Message(message) = &self.items[at].what else {
            return None;
        };
        let words = message.words.clone();
        let is_next = |item: &Item| matches!(item.what, What::Message(_));
        let after = self.items[at + 1..].iter().position(is_next);
        let end = after.map_or(self.items.len(), |after| at + 1 + after);
        self.items.drain(at..end);
        Some(words)
    }

    /// Lets go of as much text as is due. True if there is something new to see.
    pub(in crate::assistant) fn release(&mut self, now: Instant) -> bool {
        match self.running() {
            Some(What::Answer(text) | What::Thought(text)) => text.release(now),
            _ => false,
        }
    }

    /// Finds the names in what is new. `is_name` is told whether a word was marked as one. `sources` are the documents
    /// that have been read.
    pub(in crate::assistant) fn read(&mut self, is_name: impl Fn(&str, bool) -> bool, sources: &[&str]) {
        for item in &mut self.items {
            if let What::Answer(text) | What::Thought(text) = &mut item.what {
                text.read(&is_name, sources);
            }
        }
    }

    /// What is being said or thought.
    fn running(&mut self) -> Option<&mut What> {
        let at = self.end_of_work().checked_sub(1)?;
        let item = &mut self.items[at];
        (item.state == State::Running).then_some(&mut item.what)
    }

    /// What was being said or thought is complete.
    pub(super) fn settle(&mut self) {
        let Some(at) = self.end_of_work().checked_sub(1) else {
            return;
        };
        let item = &mut self.items[at];
        if let What::Answer(text) | What::Thought(text) = &mut item.what {
            text.finish();
            item.state = State::Done;
        }
    }

    /// Ends the work on the message that was read last.
    fn close(&mut self, state: State, now: Instant) {
        let now = self.waits.take().unwrap_or(now);
        self.wants_document = false;
        if let Some(plan) = self.plan_mut() {
            plan.rest(now);
        }
        for item in self.items.iter_mut().filter(|item| item.state == State::Running) {
            item.state = match &mut item.what {
                What::Message(message) => {
                    message.took = message.began.map(|began| now.duration_since(began));
                    state
                }
                What::Questions(questions) => {
                    questions.reply = None;
                    State::Stopped
                }
                _ => State::Stopped,
            };
        }
    }

    /// Where the next thing goes: after the work, and before what waits.
    fn end_of_work(&self) -> usize {
        let waiting = |item: &&Item| item.state == State::Waiting;
        self.items.len() - self.items.iter().rev().take_while(waiting).count()
    }

    pub(super) fn add(&mut self, state: State, what: What) {
        // It got through, if it had trouble to.
        if let Some(run) = self
            .run
            .as_mut()
            .filter(|run| matches!(run.phase, Phase::Offline | Phase::Busy))
        {
            run.phase = Phase::Asked;
        }
        if let Some(run) = &mut self.run {
            run.preparing = None;
        }
        let at = self.end_of_work();
        self.push(state, what);
        self.items[at..].rotate_right(1);
    }

    fn push(&mut self, state: State, what: What) {
        self.count += 1;
        let id = self.count;
        self.items.push(Item { id, state, what });
    }
}

impl Run {
    fn new(phase: Phase) -> Self {
        Self {
            phase,
            preparing: None,
            stopping: None,
        }
    }
}

impl Item {
    fn is_message(&self, sent: &str) -> bool {
        matches!(&self.what, What::Message(message) if message.sent == sent)
    }
}
