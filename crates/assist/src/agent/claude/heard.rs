//! What Claude Code says, a line of JSON at a time, and what it comes to.

use serde_json::Value;

use super::{answers::Asked, lines::SEARCH, spent, trouble::Trouble};
use crate::agent::{Event, Phase, Spent, models::name_of, protocol::SERVER};

/// What a line from it comes to.
pub(super) enum Line {
    Heard(Event),
    Asked(Asked),
    /// Nothing for us.
    Other,
}

/// Listens to it, and remembers of an answer what its end depends on.
#[derive(Default)]
pub(super) struct Listener {
    trouble: Trouble,
    /// The searches that are on their way, by id.
    searches: Vec<String>,
    spent: Vec<Spent>,
}

impl Listener {
    /// Reads a line. What it doesn't know it leaves out, as each version of the program says more.
    pub fn read(&mut self, line: &str) -> Line {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Line::Other;
        };
        self.trouble.read(&line);
        let heard = match line["type"].as_str() {
            Some("control_request") => return Asked::read(&line).map_or(Line::Other, Line::Asked),
            Some("stream_event") => streamed(&line["event"]),
            Some("command_lifecycle") => message(&line),
            Some("system") => system(&line),
            Some("assistant") => self.search(&line),
            Some("user") => self.found(&line),
            Some("result") => {
                self.spent = spent::read(&line);
                Some(self.end(&line))
            }
            _ => None,
        };
        heard.map_or(Line::Other, Line::Heard)
    }

    /// Each use of a tool comes in a line of its own.
    fn search(&mut self, line: &Value) -> Option<Event> {
        let mut blocks = line["message"]["content"].as_array()?.iter();
        let block = blocks.find(|block| block["type"] == "tool_use" && block["name"] == SEARCH)?;
        let id = block["id"].as_str()?.to_owned();
        self.searches.push(id.clone());
        let words = block["input"]["query"].as_str().unwrap_or_default().to_owned();
        Some(Event::Searches { id, words })
    }

    fn found(&mut self, line: &Value) -> Option<Event> {
        let blocks = line["message"]["content"].as_array()?;
        let of = |block: &Value| Some((block["tool_use_id"].as_str()?.to_owned(), addresses(&block["content"])));
        let (id, addresses) = blocks
            .iter()
            .filter_map(of)
            .find(|(id, _)| self.searches.contains(id))?;
        self.searches.retain(|search| *search != id);
        Some(Event::Found { id, addresses })
    }

    /// What the conversation has taken so far, once after each answer.
    pub fn spent(&mut self) -> Option<Event> {
        let spent = std::mem::take(&mut self.spent);
        (!spent.is_empty()).then_some(Event::Spent(spent))
    }

    /// How an answer ended. One that was stopped counts as an error there, but not here.
    fn end(&mut self, line: &Value) -> Event {
        let is_stopped = line["terminal_reason"]
            .as_str()
            .is_some_and(|why| why.starts_with("aborted"));
        let trouble = self.trouble.end(line);
        match line["is_error"] == true && !is_stopped {
            true => Event::Failed(trouble),
            false => Event::Done { is_stopped },
        }
    }
}

/// The addresses of what a search says, which are in a list of JSON on a line of its own: `Links: [{"title", "url"}]`.
fn addresses(said: &Value) -> Vec<String> {
    let parts = said.as_array().into_iter().flatten();
    let texts = parts.filter_map(|part| part["text"].as_str()).chain(said.as_str());
    let lists = texts
        .flat_map(str::lines)
        .filter_map(|line| line.strip_prefix("Links: "));
    lists
        .filter_map(|list| serde_json::from_str::<Vec<Value>>(list).ok())
        .flatten()
        .filter_map(|link| link["url"].as_str().map(str::to_owned))
        .collect()
}

/// A piece of what it writes or thinks.
fn streamed(event: &Value) -> Option<Event> {
    let delta = &event["delta"];
    match event["type"].as_str()? {
        "content_block_start" => match event["content_block"]["type"].as_str()? {
            "text" => Some(Event::Paragraph),
            "thinking" => Some(Event::Phase(Phase::Thinking)),
            "tool_use" => Some(Event::Calls(plain(event["content_block"]["name"].as_str()?))),
            _ => None,
        },
        "content_block_delta" => match delta["type"].as_str()? {
            "text_delta" => Some(Event::Words(delta["text"].as_str()?.to_owned())),
            "thinking_delta" => {
                let thought = delta["thinking"].as_str().filter(|thought| !thought.is_empty())?;
                Some(Event::Thought(thought.to_owned()))
            }
            "input_json_delta" => {
                let letters = delta["partial_json"].as_str()?.chars().count();
                (letters > 0).then_some(Event::CallGrew(letters))
            }
            _ => None,
        },
        _ => None,
    }
}

/// The name of a tool as we know it.
fn plain(name: &str) -> String {
    let ours = name.strip_prefix("mcp__").and_then(|name| name.strip_prefix(SERVER));
    let ours = ours.and_then(|name| name.strip_prefix("__"));
    ours.unwrap_or(name).to_owned()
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

/// What it says of itself: which model it runs, and how it gets on with it.
fn system(line: &Value) -> Option<Event> {
    match line["subtype"].as_str()? {
        "init" => Some(Event::Model(name_of(line["model"].as_str()?))),
        "status" if line["status"] == "requesting" => Some(Event::Phase(Phase::Asked)),
        // Without a status there was no answer at all, so it never got there.
        "api_retry" if line["error_status"].is_null() => Some(Event::Phase(Phase::Offline)),
        "api_retry" => Some(Event::Phase(Phase::Busy)),
        _ => None,
    }
}
