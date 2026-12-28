//! A log of what agents are told, say and do, with the time of each, to find out afterwards where one went wrong. It is
//! a SQLite file on this computer, which any program for those can read. `schema.sql` says what is in it.
//!
//! - `writer`: the thread that writes it

#[cfg(test)]
mod tests;
mod writer;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::SystemTime,
};

use serde_json::{Value, json};

use crate::{Answer, Event, Start, Tool, Tools};
use writer::{Answered, Entry, Point, Told, Writer};

/// The agent that the user talks to.
const MAIN: &str = "main";

/// Writes down what one agent does. Nobody waits for it: a thread of its own writes, until the last copy is gone.
#[derive(Clone)]
pub struct Log {
    entries: mpsc::Sender<Entry>,
    /// Which agent of the conversation it is.
    agent: String,
    /// The version of this program.
    version: String,
}

impl Log {
    /// Opens the log in `file`, or begins it, for the conversation with this id. `trouble` is told if it can't be
    /// written, once. Nothing more is written then.
    pub fn open(
        file: PathBuf,
        conversation: String,
        project: &Path,
        version: &str,
        trouble: impl FnOnce(String) + Send + 'static,
    ) -> Self {
        let (entries, told) = mpsc::channel();
        let project = project.display().to_string();
        std::thread::spawn(move || {
            let written = Writer::open(&file, &conversation, &project).and_then(|writer| writer.write(&told));
            if let Err(why) = written {
                trouble(why.to_string());
            }
        });
        Self {
            entries,
            agent: MAIN.to_owned(),
            version: version.to_owned(),
        }
    }

    /// For another agent in the same conversation. `name` says what it was started for.
    pub fn beside(&self, name: String) -> Self {
        Self {
            agent: name,
            ..self.clone()
        }
    }

    /// Something the user did, in words.
    pub fn note(&self, words: &str) {
        self.point("note", |point| point.text = Some(words.to_owned()));
    }

    /// Deletes what was written of these conversations, for good.
    pub fn forget(file: &Path, conversations: &[String]) -> Result<(), String> {
        writer::forget(file, conversations).map_err(|why| why.to_string())
    }

    pub(crate) fn started(&self, start: &Start) {
        let given = json!({
            "version": self.version,
            "model": start.choice.model,
            "effort": start.choice.effort,
            "may_search": start.may_search,
            "goes_on": start.session.as_ref().is_some_and(|session| session.is_old),
        });
        self.point("start", |point| {
            point.name = Some(start.kind.name().to_owned());
            point.given = Some(given.to_string());
            point.text = Some(start.instructions.clone());
        });
    }

    pub(crate) fn said(&self, words: &str) {
        self.point("message", |point| point.text = Some(words.to_owned()));
    }

    pub(crate) fn heard(&self, event: &Event) {
        let text = |words: &str| Some(words.to_owned());
        match event {
            Event::Phase(phase) => self.point("phase", |point| point.name = Some(format!("{phase:?}"))),
            Event::Model(name) => self.point("model", |point| point.name = text(name)),
            // The message itself is there already.
            Event::Taken(_) => {}
            Event::Dropped(_) => self.point("phase", |point| point.name = text("Dropped")),
            Event::Thought(more) => self.more("thought", more),
            Event::Words(more) => self.more("answer", more),
            Event::Paragraph => self.tell(Told::Break),
            Event::Calls(name) => self.tell(Told::Writing(name.clone())),
            Event::CallGrew(letters) => self.tell(Told::Grew(*letters)),
            Event::Searches { words, .. } => self.point("search", |point| point.given = text(words)),
            Event::Found { addresses, .. } => self.point("search", |point| point.text = Some(addresses.join("\n"))),
            Event::Spent(spent) => {
                for of in spent {
                    let tokens = json!({ "input": of.input, "output": of.output, "cache_read": of.cache_read,
                                         "cache_write": of.cache_write, "dollars": of.dollars });
                    self.point("spent", |point| {
                        (point.name, point.text) = (text(&of.model), Some(tokens.to_string()));
                    });
                }
            }
            Event::Done { is_stopped } => {
                let how = if *is_stopped { "stopped" } else { "done" };
                self.point("end", |point| point.name = text(how));
            }
            Event::Failed(why) => self.failed("failed", format!("{why:?}")),
            Event::Ended(why) => self.failed("program ended", format!("{why:?}")),
        }
    }

    /// The same tools, with each use of one written down.
    pub(crate) fn tools(&self, tools: Arc<dyn Tools>) -> Arc<dyn Tools> {
        let log = self.clone();
        Arc::new(Logged { tools, log })
    }

    fn failed(&self, name: &str, why: String) {
        self.point("end", |point| {
            (point.name, point.text, point.failed) = (Some(name.to_owned()), Some(why), true);
        });
    }

    fn point(&self, kind: &'static str, fill: impl FnOnce(&mut Point)) {
        let mut point = Point::default();
        fill(&mut point);
        self.tell(Told::Point(kind, point));
    }

    fn more(&self, kind: &'static str, words: &str) {
        self.tell(Told::More(kind, words.to_owned()));
    }

    fn tell(&self, what: Told) {
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        // If the log couldn't be written, that was told already.
        let _ = self.entries.send(Entry {
            agent: self.agent.clone(),
            at: since.unwrap_or_default().as_secs_f64(),
            what,
        });
    }
}

/// Tools whose uses are written down.
struct Logged {
    tools: Arc<dyn Tools>,
    log: Log,
}

impl Tools for Logged {
    fn list(&self) -> Vec<Tool> {
        self.tools.list()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        /// Tells a call from others at the same time.
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let call = COUNT.fetch_add(1, Ordering::Relaxed);
        self.log.tell(Told::Called {
            call,
            name: name.to_owned(),
            given: given.to_string(),
        });
        let answer = self.tools.answer(name, given);
        let (text, pictures) = match &answer {
            Ok(answer) => (answer.text.clone(), answer.pictures.len()),
            Err(why) => (why.clone(), 0),
        };
        let failed = answer.is_err();
        let said = Answered { text, pictures, failed };
        self.log.tell(Told::Answered { call, answer: said });
        answer
    }
}
