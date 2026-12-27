//! What Claude Code says, a line of JSON at a time, and what it comes to.

use serde_json::Value;

use super::{answers::Asked, trouble::Trouble};
use crate::agent::{Event, Phase};

/// What a line from it comes to.
pub(super) enum Line {
    Heard(Event),
    Asked(Asked),
    /// Nothing for us.
    Other,
}

/// Listens to it, and remembers of an answer what its end depends on.
#[derive(Default)]
pub(super) struct Listener(Trouble);

impl Listener {
    /// Reads a line. What it doesn't know it leaves out, as each version of the program says more.
    pub fn read(&mut self, line: &str) -> Line {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Line::Other;
        };
        self.0.read(&line);
        let heard = match line["type"].as_str() {
            Some("control_request") => return Asked::read(&line).map_or(Line::Other, Line::Asked),
            Some("stream_event") => streamed(&line["event"]),
            Some("command_lifecycle") => message(&line),
            Some("system") => phase(&line),
            Some("result") => Some(self.end(&line)),
            _ => None,
        };
        heard.map_or(Line::Other, Line::Heard)
    }

    /// How an answer ended. One that was stopped counts as an error there, but not here.
    fn end(&mut self, line: &Value) -> Event {
        let is_stopped = line["terminal_reason"]
            .as_str()
            .is_some_and(|why| why.starts_with("aborted"));
        let trouble = self.0.end(line);
        match line["is_error"] == true && !is_stopped {
            true => Event::Failed(trouble),
            false => Event::Done { is_stopped },
        }
    }
}

/// A piece of what it writes or thinks.
fn streamed(event: &Value) -> Option<Event> {
    let delta = &event["delta"];
    match event["type"].as_str()? {
        "content_block_start" => match event["content_block"]["type"].as_str()? {
            "text" => Some(Event::Paragraph),
            "thinking" => Some(Event::Phase(Phase::Thinking)),
            _ => None,
        },
        "content_block_delta" => match (delta["text"].as_str(), delta["thinking"].as_str()) {
            (Some(words), _) => Some(Event::Words(words.to_owned())),
            (_, Some(thought)) if !thought.is_empty() => Some(Event::Thought(thought.to_owned())),
            _ => None,
        },
        _ => None,
    }
}

/// What became of something that was said to it.
fn message(line: &Value) -> Option<Event> {
    let id = line["command_uuid"].as_str()?.to_owned();
    match line["state"].as_str()? {
        "started" => Some(Event::Taken(id)),
        "cancelled" => Some(Event::Dropped(id)),
        _ => None,
    }
}

fn phase(line: &Value) -> Option<Event> {
    match line["subtype"].as_str()? {
        "status" if line["status"] == "requesting" => Some(Event::Phase(Phase::Asked)),
        // Without a status there was no answer at all, so it never got there.
        "api_retry" if line["error_status"].is_null() => Some(Event::Phase(Phase::Offline)),
        "api_retry" => Some(Event::Phase(Phase::Busy)),
        _ => None,
    }
}
