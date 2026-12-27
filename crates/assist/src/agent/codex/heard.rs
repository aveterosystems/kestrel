//! What Codex says while it works on an answer.

use serde_json::Value;

use crate::agent::{Event, Phase};

/// What something it tells comes to. What it doesn't know it leaves out.
pub(super) fn heard(what: &str, given: &Value) -> Option<Event> {
    let more = || given["delta"].as_str().map(str::to_owned);
    match what {
        "item/started" => match given["item"]["type"].as_str()? {
            "agentMessage" => Some(Event::Paragraph),
            "reasoning" => Some(Event::Phase(Phase::Thinking)),
            _ => None,
        },
        // It has what it asked for, and goes back to the model.
        "item/completed" if given["item"]["type"] == "dynamicToolCall" => Some(Event::Phase(Phase::Asked)),
        "item/agentMessage/delta" => more().map(Event::Words),
        "item/reasoning/summaryTextDelta" => more().map(Event::Thought),
        "item/reasoning/summaryPartAdded" if given["summaryIndex"].as_u64() > Some(0) => {
            Some(Event::Thought("\n\n".to_owned()))
        }
        _ => None,
    }
}
