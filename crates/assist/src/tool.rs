//! What the agent can ask of this program.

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
