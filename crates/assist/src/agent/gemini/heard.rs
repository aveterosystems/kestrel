//! What Antigravity says while it works on an answer.

use serde_json::Value;

use super::trouble;
use crate::agent::{Event, Failure, Phase, protocol::SERVER};

/// Its own tools that every agent of it has. They reach only what our server offers, which is tools and nothing else,
/// and the work that these have started.
const HARMLESS: [&str; 3] = ["list_resources", "read_resource", "manage_task"];

/// What an update comes to.
pub(super) enum Update {
    Event(Event),
    /// The answer ended in an error, which it says in words.
    Trouble(Failure),
    /// It uses this tool, which isn't ours.
    Foreign(String),
}

#[derive(Default)]
pub(super) struct Listener {
    /// The message that its last words belonged to.
    message: Value,
}

impl Listener {
    /// What it doesn't know it leaves out.
    pub fn read(&mut self, update: &Value) -> Vec<Update> {
        let words = || update["content"]["text"].as_str().unwrap_or_default().to_owned();
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                if let Some(why) = trouble::said(&words()) {
                    return vec![Update::Trouble(why)];
                }
                let is_new = self.message != update["messageId"];
                self.message = update["messageId"].clone();
                let begins = is_new.then_some(Event::Paragraph);
                let events = begins.into_iter().chain([Event::Words(words())]);
                events.map(Update::Event).collect()
            }
            Some("agent_thought_chunk") => vec![Update::Event(Event::Thought(words()))],
            Some("tool_call" | "tool_call_update") => tool(update).into_iter().collect(),
            _ => vec![],
        }
    }
}

fn tool(update: &Value) -> Option<Update> {
    if !is_ours(update) {
        return Some(Update::Foreign(name(update)));
    }
    // It has what it asked for, and goes back to the model.
    let is_over = matches!(update["status"].as_str(), Some("completed" | "failed"));
    is_over.then_some(Update::Event(Event::Phase(Phase::Asked)))
}

/// What it calls the tool that it uses.
pub(super) fn name(call: &Value) -> String {
    call["name"].as_str().unwrap_or("without a name").to_owned()
}

/// Whether a use of a tool is one of ours, or harmless.
pub(super) fn is_ours(call: &Value) -> bool {
    let Some(name) = call["name"].as_str() else {
        return false;
    };
    HARMLESS.contains(&name)
        || name
            .strip_prefix("mcp_")
            .is_some_and(|rest| rest.strip_prefix(SERVER).is_some_and(|rest| rest.starts_with('_')))
}
