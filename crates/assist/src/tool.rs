//! What the agent can ask of this program.

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

/// One thing the agent can ask for.
#[derive(Clone, Debug)]
pub struct Tool {
    pub name: &'static str,
    /// What it gives and when to use it, for the agent to read.
    pub about: &'static str,
    /// What it takes, by name, each as a JSON schema.
    pub takes: Value,
    /// Which of those it can't do without.
    pub needs: &'static [&'static str],
    /// It changes something, so the agent waits for it before it uses another.
    pub changes: bool,
    /// What the user reads while it is used, and afterwards.
    pub words: StepWords,
}

/// How a use of a tool reads: "Reading U3", "Read U3", "Couldn't read U3".
#[derive(Clone, Copy, Debug)]
pub struct StepWords {
    pub running: &'static str,
    pub done: &'static str,
    pub failed: &'static str,
    /// What it is about, from what the tool was given.
    pub what: fn(&Value) -> String,
}

/// The tools, and who answers when one is used.
pub trait Tools: Send + Sync + 'static {
    fn list(&self) -> Vec<Tool>;

    /// Gives the answer in words, or what went wrong and what to do about it. It is called away from the window, and may
    /// be called again before it is done.
    fn call(&self, name: &str, given: &Value) -> Result<String, String>;

    /// What the agent gets: the words of `call`, and pictures if whoever answers has some to show.
    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        self.call(name, given).map(Answer::from)
    }
}

/// What a tool gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    /// PNGs that the agent looks at.
    ///
    /// Claude Code takes 25,000 tokens of one answer, words and pictures together, and leaves out the rest with a note.
    /// It counts about 1,600 for a picture, whatever its size, so 14 fit (tried with 2.1.353). It shrinks what is larger
    /// than its model sees: 2576 dots along the longer side, or 4784 patches of 28 × 28 dots.
    pub pictures: Vec<Vec<u8>>,
}

impl From<String> for Answer {
    fn from(text: String) -> Self {
        Self {
            text,
            pictures: Vec::new(),
        }
    }
}

impl Answer {
    /// As the Model Context Protocol writes it.
    pub(crate) fn written(&self) -> Vec<Value> {
        let text = json!({ "type": "text", "text": self.text });
        let pictures = self
            .pictures
            .iter()
            .map(|png| json!({ "type": "image", "data": BASE64_STANDARD.encode(png), "mimeType": "image/png" }));
        std::iter::once(text).chain(pictures).collect()
    }
}

impl Tool {
    /// As the Model Context Protocol writes it.
    pub(crate) fn written(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.about,
            "inputSchema": { "type": "object", "properties": self.takes, "required": self.needs },
            "annotations": { "readOnlyHint": !self.changes, "destructiveHint": false },
        })
    }
}
