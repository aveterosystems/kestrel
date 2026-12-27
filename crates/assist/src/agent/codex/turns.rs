//! What Codex has read of what was said to it, and what it works on. It reads nothing before it has a thread, and takes
//! the next question only after the answer before it, so what is said meanwhile waits here or is added to that answer.

use serde_json::Value;

use super::lines;
use crate::agent::{Event, Failure, Heard, Phase};

/// Something it hasn't read yet.
struct Said {
    id: String,
    words: String,
    is_sent: bool,
    /// The user stopped the answer before it was read.
    is_stopped: bool,
}

/// An answer it works on.
enum Turn {
    None,
    /// It was asked for one.
    Starting,
    Runs(String),
}

pub(super) struct Turns {
    /// `None` until it has begun one.
    thread: Option<String>,
    effort: Option<String>,
    turn: Turn,
    unread: Vec<Said>,
    is_stopping: bool,
}

impl Turns {
    pub fn new(effort: Option<String>) -> Self {
        Self {
            thread: None,
            effort,
            turn: Turn::None,
            unread: vec![],
            is_stopping: false,
        }
    }

    pub fn say(&mut self, id: &str, words: &str) -> Vec<Value> {
        self.unread.push(Said {
            id: id.to_owned(),
            words: words.to_owned(),
            is_sent: false,
            is_stopped: false,
        });
        self.go_on()
    }

    /// Stops the answer, and drops what was said before this.
    pub fn stop(&mut self) -> Vec<Value> {
        self.is_stopping = self.thread.is_none() || !matches!(self.turn, Turn::None);
        self.unread.iter_mut().for_each(|said| said.is_stopped = true);
        self.interrupt().into_iter().collect()
    }

    /// It has a thread.
    pub fn begin(&mut self, thread: &str) -> Vec<Heard> {
        self.thread = Some(thread.to_owned());
        let mut heard = vec![];
        if std::mem::take(&mut self.is_stopping) {
            heard = self.drop_stopped();
            heard.push(Heard::Event(Event::Done { is_stopped: true }));
        }
        heard.extend(self.goes_on());
        heard
    }

    pub fn started(&mut self, turn: &Value) -> Vec<Heard> {
        self.turn = Turn::Runs(turn["id"].as_str().unwrap_or_default().to_owned());
        match self.is_stopping {
            true => self.interrupt().map(Heard::Reply).into_iter().collect(),
            false => self.goes_on(),
        }
    }

    pub fn taken(&mut self, id: &str) -> Vec<Heard> {
        self.unread.retain(|said| said.id != id);
        vec![
            Heard::Event(Event::Taken(id.to_owned())),
            Heard::Event(Event::Phase(Phase::Asked)),
        ]
    }

    /// The answer has ended. `why` is what went wrong, if it says that something did.
    pub fn completed(&mut self, turn: &Value, why: Failure) -> Vec<Heard> {
        self.turn = Turn::None;
        self.is_stopping = false;
        // What was added to it and not read is asked anew.
        self.unread.iter_mut().for_each(|said| said.is_sent = false);
        let status = turn["status"].as_str();
        if status == Some("failed") {
            let mut heard = self.drop_all();
            heard.push(Heard::Event(Event::Failed(why)));
            return heard;
        }
        let mut heard = self.drop_stopped();
        let is_stopped = status == Some("interrupted");
        heard.push(Heard::Event(Event::Done { is_stopped }));
        heard.extend(self.goes_on());
        heard
    }

    /// It won't read anything of what still waits.
    pub fn drop_all(&mut self) -> Vec<Heard> {
        self.turn = Turn::None;
        self.unread.iter_mut().for_each(|said| said.is_stopped = true);
        self.drop_stopped()
    }

    fn drop_stopped(&mut self) -> Vec<Heard> {
        let stopped = self.unread.extract_if(.., |said| said.is_stopped);
        stopped.map(|said| Heard::Event(Event::Dropped(said.id))).collect()
    }

    fn goes_on(&mut self) -> Vec<Heard> {
        self.go_on().into_iter().map(Heard::Reply).collect()
    }

    /// Passes on what waits: the first as a question, or all as additions to the answer that is being given.
    fn go_on(&mut self) -> Vec<Value> {
        let Some(thread) = self.thread.as_deref().filter(|_| !self.is_stopping) else {
            return vec![];
        };
        let mut waiting = self.unread.iter_mut().filter(|said| !said.is_sent);
        match &self.turn {
            Turn::Starting => vec![],
            Turn::None => {
                let Some(said) = waiting.next() else {
                    return vec![];
                };
                said.is_sent = true;
                self.turn = Turn::Starting;
                vec![lines::turn(thread, &said.id, &said.words, self.effort.as_deref())]
            }
            Turn::Runs(turn) => waiting
                .map(|said| {
                    said.is_sent = true;
                    lines::steer(thread, turn, &said.id, &said.words)
                })
                .collect(),
        }
    }

    /// While it is still starting there is nothing yet that could be named, so that waits.
    fn interrupt(&self) -> Option<Value> {
        match (&self.thread, &self.turn) {
            (Some(thread), Turn::Runs(turn)) => Some(lines::interrupt(thread, turn)),
            _ => None,
        }
    }
}
