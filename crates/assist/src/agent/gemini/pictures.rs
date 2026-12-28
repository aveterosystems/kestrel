//! Pictures that a tool gives. Antigravity shows the model only small ones, up to about 10 KB, and puts others in a file
//! that it can't open here. In a message there is no such limit, so they go in one that joins the answer.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc::Sender},
    time::Duration,
};

use serde_json::Value;

use super::lines;
use crate::{Answer, Tool, Tools, new_id};

/// How long a tool waits for its pictures to join the answer. That takes about a second.
const PATIENCE: Duration = Duration::from_secs(20);

/// The way from the tools to the conversation, beside what is said there.
#[derive(Default)]
pub(super) struct Way {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    lines: Option<Sender<Value>>,
    /// Only while it works on an answer. At another time they would be taken for a question.
    session: Option<String>,
    /// The messages that the conversation hasn't been told of.
    sent: Vec<String>,
    /// Those that haven't joined the answer yet.
    waiting: Vec<String>,
}

impl Way {
    pub fn connect(&self, lines: &Sender<Value>) {
        self.state().lines = Some(lines.clone());
    }

    /// Tells it whether there is an answer to join, and in which conversation.
    pub fn open(&self, session: Option<&str>) {
        let mut state = self.state();
        state.session = session.map(str::to_owned);
        if session.is_none() {
            state.waiting.clear();
        }
        self.changed.notify_all();
    }

    /// The messages since the last time.
    pub fn sent(&self) -> Vec<String> {
        std::mem::take(&mut self.state().sent)
    }

    /// The answer goes on under this message now.
    pub fn joined(&self, id: &str) {
        self.state().waiting.retain(|waiting| waiting != id);
        self.changed.notify_all();
    }

    /// Sends the pictures, and waits until they are part of the answer. `false` if there is none.
    fn send(&self, tool: &str, pictures: &[Vec<u8>]) -> bool {
        let id = new_id();
        let mut state = self.state();
        let (Some(session), Some(to)) = (&state.session, &state.lines) else {
            return false;
        };
        if to.send(lines::pictures(session, &id, tool, pictures)).is_err() {
            return false;
        }
        state.sent.push(id.clone());
        state.waiting.push(id.clone());
        // If it takes too long, they are read a step later.
        let _ = self
            .changed
            .wait_timeout_while(state, PATIENCE, |state| state.waiting.contains(&id));
        true
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Nothing in here is left half done.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Our tools, with their pictures going the other way.
pub(super) struct Shown {
    pub tools: Arc<dyn Tools>,
    pub way: Arc<Way>,
}

impl Tools for Shown {
    fn list(&self) -> Vec<Tool> {
        self.tools.list()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.tools.call(name, given)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        let mut answer = self.tools.answer(name, given)?;
        if !answer.pictures.is_empty() && self.way.send(name, &answer.pictures) {
            answer.pictures.clear();
            answer.text += "\n\nThe pictures are in a message of their own, beside this.";
        }
        Ok(answer)
    }
}
