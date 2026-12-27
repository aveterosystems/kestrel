//! What Antigravity has read of what was said to it, and what it works on. It answers a question with a result once the
//! answer is complete, or when a later question has joined the answer, which then goes on under that one.

use serde_json::Value;

use super::lines;
use crate::agent::{Event, Failure, Heard, Phase};

/// A question or another message it was sent and hasn't given a result for.
struct Asked {
    id: String,
    is_taken: bool,
}

#[derive(Default)]
pub(super) struct Turns {
    /// `None` until it has begun one.
    session: Option<String>,
    asked: Vec<Asked>,
    /// What can't be sent yet, with its id.
    waiting: Vec<(String, String)>,
    is_stopping: bool,
}

impl Turns {
    pub fn say(&mut self, id: &str, words: &str) -> Vec<Value> {
        self.waiting.push((id.to_owned(), words.to_owned()));
        self.go_on()
    }

    /// Stops the answer, and drops what was said before this.
    pub fn stop(&mut self) -> Vec<Value> {
        self.is_stopping = self.session.is_none() || !self.asked.is_empty();
        let session = self.session.as_deref().filter(|_| !self.asked.is_empty());
        session.map(lines::cancel).into_iter().collect()
    }

    /// It has a conversation, and all is chosen for it.
    pub fn begin(&mut self, session: &str) -> Vec<Heard> {
        self.session = Some(session.to_owned());
        let mut heard = vec![];
        if std::mem::take(&mut self.is_stopping) {
            heard = self.drop_waiting();
            heard.push(Heard::Event(Event::Done { is_stopped: true }));
        }
        heard.extend(self.goes_on());
        heard
    }

    /// It does something, so it has read the question it is at.
    pub fn at_work(&mut self) -> Vec<Heard> {
        let Some(asked) = self.asked.first_mut().filter(|asked| !asked.is_taken) else {
            return vec![];
        };
        asked.is_taken = true;
        vec![
            Heard::Event(Event::Taken(asked.id.clone())),
            Heard::Event(Event::Phase(Phase::Asked)),
        ]
    }

    /// A message that isn't the user's has joined the answer. Nobody is told of it.
    pub fn add(&mut self, id: String) {
        self.asked.push(Asked { id, is_taken: true });
    }

    /// What it is at. Its answer goes on under this.
    pub fn first(&self) -> Option<&str> {
        Some(&self.asked.first()?.id)
    }

    /// The conversation, while it works on an answer that isn't to be stopped.
    pub fn answering(&self) -> Option<&str> {
        let is_at_it = !self.asked.is_empty() && !self.is_stopping;
        self.session.as_deref().filter(|_| is_at_it)
    }

    pub fn is_asked(&self, id: &str) -> bool {
        self.asked.iter().any(|asked| asked.id == id)
    }

    /// The result for a question. `why` is what went wrong, if something did.
    pub fn completed(&mut self, id: &str, is_cancelled: bool, why: Option<Failure>) -> Vec<Heard> {
        let mut heard = vec![];
        if !is_cancelled && self.asked.first().is_some_and(|asked| asked.id == id) {
            heard = self.at_work();
        }
        let of = self.asked.iter().position(|asked| asked.id == id);
        if let Some(asked) = of.map(|at| self.asked.remove(at)).filter(|asked| !asked.is_taken) {
            heard.push(Heard::Event(Event::Dropped(asked.id)));
        }
        if let Some(why) = why {
            heard.extend(self.drop_all());
            heard.push(Heard::Event(Event::Failed(why)));
        } else if self.asked.is_empty() {
            let is_stopped = std::mem::take(&mut self.is_stopping) || is_cancelled;
            heard.push(Heard::Event(Event::Done { is_stopped }));
            heard.extend(self.goes_on());
        }
        heard
    }

    /// It won't read anything of what still waits.
    fn drop_all(&mut self) -> Vec<Heard> {
        self.is_stopping = false;
        let unread = self.asked.drain(..).filter(|asked| !asked.is_taken);
        let mut heard: Vec<Heard> = unread.map(|asked| Heard::Event(Event::Dropped(asked.id))).collect();
        heard.extend(self.drop_waiting());
        heard
    }

    fn drop_waiting(&mut self) -> Vec<Heard> {
        let waiting = self.waiting.drain(..);
        waiting.map(|(id, _)| Heard::Event(Event::Dropped(id))).collect()
    }

    fn goes_on(&mut self) -> Vec<Heard> {
        self.go_on().into_iter().map(Heard::Reply).collect()
    }

    /// Sends what waits. After a stop that has to wait, or it would be stopped as well.
    fn go_on(&mut self) -> Vec<Value> {
        let Some(session) = self.session.as_deref().filter(|_| !self.is_stopping) else {
            return vec![];
        };
        let sent = self.waiting.drain(..).map(|(id, words)| {
            let line = lines::question(session, &id, &words);
            self.asked.push(Asked { id, is_taken: false });
            line
        });
        sent.collect()
    }
}
