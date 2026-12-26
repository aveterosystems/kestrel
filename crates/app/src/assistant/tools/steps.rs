//! What each use of a tool is called in the panel: one line while it works, and one when it is done.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use super::given;
use crate::checks::Set;

/// One use of a tool.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Step {
    /// Tells it from the others, as several can be on their way.
    pub id: u64,
    /// "Reading U3", or "Read U3" when it is done.
    pub words: String,
    pub is_done: bool,
    /// What it came to, if a figure says so.
    pub figure: String,
    /// The checks it ran, whose table shows the same.
    pub checked: Option<Set>,
    is_of: Is,
}

/// The words of a step: on its way, done, and what it is about.
#[derive(Clone, Debug, PartialEq)]
struct Is(&'static str, &'static str, String);

impl Step {
    pub(in crate::assistant) fn begun(name: &str, given: &Value) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let is_of = in_words(name, given);
        Self {
            id: COUNT.fetch_add(1, Ordering::Relaxed),
            words: format!("{} {}", is_of.0, is_of.2),
            is_done: false,
            figure: String::new(),
            checked: (name == "run_checks").then(|| super::checks::set(given)),
            is_of,
        }
    }

    /// `None` when it could not be done.
    pub(in crate::assistant) fn ended(self, figure: Option<String>) -> Self {
        Self {
            words: format!("{} {}", self.is_of.1, self.is_of.2),
            is_done: true,
            figure: figure.unwrap_or_else(|| "–".to_owned()),
            ..self
        }
    }
}

fn in_words(name: &str, given: &Value) -> Is {
    let some = |key: &str, else_words: &str| match &given::names(given, key)[..] {
        [] => else_words.to_owned(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    };
    match name {
        "find" => Is("Looking for", "Looked for", some("words", "parts and nets")),
        "read_parts" => Is("Reading", "Read", some("parts", "parts")),
        "read_nets" => Is("Reading", "Read", some("nets", "nets")),
        "measure" => Is(
            "Measuring",
            "Measured",
            format!("{} to {}", some("from", "parts"), some("to", "a part")),
        ),
        "read_setup" => Is("Reading", "Read", "the board setup".to_owned()),
        "run_checks" => Is("Checking", "Checked", checked(given)),
        "simulate" if given["what"] == "heat" => Is("Solving", "Solved", "heat".to_owned()),
        "simulate" => Is("Solving", "Solved", "voltage drop".to_owned()),
        _ => Is("Reading", "Read", "the design".to_owned()),
    }
}

/// What the checks were asked about, in words.
fn checked(given: &Value) -> String {
    let of = given["of"].as_str().unwrap_or("board");
    let one = |key: &str| given::names(given, key).pop();
    match (one("kind"), one("about")) {
        (None, None) => format!("the {of}"),
        (Some(kind), None) => format!("the {of}, {}", kind.to_lowercase()),
        (_, Some(about)) => format!("the {of}, {about}"),
    }
}
