//! One use of a tool, as the panel shows it: what it is about, and what came of it.

use std::sync::atomic::{AtomicU64, Ordering};

use ecad_assist::{StepWords, Tool};
use serde_json::Value;

use super::{Exchange, given};
use crate::{assistant::conversation::State, checks::Set};

static COUNT: AtomicU64 = AtomicU64::new(0);

const SEARCH: StepWords = StepWords {
    running: "Searching the web for",
    done: "Searched the web for",
    failed: "Couldn't search the web for",
    what: |_| String::new(),
};

/// One use of a tool.
#[derive(Clone, Debug)]
pub(crate) struct Step {
    /// Tells it from the others, as several can be on their way.
    pub id: u64,
    words: StepWords,
    /// What it is about, such as "U3".
    what: String,
    /// What it came to, if a figure says so.
    pub figure: String,
    /// The checks it ran, whose table shows the same.
    pub checked: Option<Set>,
    /// What it was given and what it answered.
    pub exchange: Exchange,
}

impl Step {
    pub(in crate::assistant) fn begun(tool: &Tool, given: &Value) -> Self {
        let mut what = (tool.words.what)(given);
        if what.is_empty() {
            what = ecad_actions::find(tool.name).map_or("", |kind| kind.object).to_owned();
        }
        Self {
            checked: (tool.name == "run_checks").then(|| super::checks::set(given)),
            exchange: Exchange::of(tool.name, given),
            ..Self::of(tool.words, what)
        }
    }

    /// One in these words.
    pub(super) fn of(words: StepWords, what: String) -> Self {
        Self {
            id: COUNT.fetch_add(1, Ordering::Relaxed),
            words,
            what,
            figure: String::new(),
            checked: None,
            exchange: Exchange::default(),
        }
    }

    /// The agent's own search of the web, which is none of our tools.
    pub(in crate::assistant) fn search(words: &str) -> Self {
        Self {
            exchange: Exchange::of("search", &words.into()),
            ..Self::of(SEARCH, words.to_owned())
        }
    }

    /// "Reading U3", and once it is over "Read U3" or "Couldn't read U3".
    pub(in crate::assistant) fn told(&self, state: State) -> String {
        let verb = match state {
            State::Done => self.words.done,
            State::Failed => self.words.failed,
            State::Waiting | State::Running | State::Stopped => self.words.running,
        };
        format!("{verb} {}", self.what)
    }
}

/// The names a tool was given, in a few words.
pub(super) fn named(given: &Value, key: &str, else_words: &str) -> String {
    match &given::names(given, key)[..] {
        [] => else_words.to_owned(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    }
}
