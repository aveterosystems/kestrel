//! What is written to Claude Code and read from it, a line of JSON at a time.
//!
//! This is how its own SDKs talk to it. Tools go through the same pipe, so no port is opened for them.

use serde_json::{Value, json};

use super::{Event, answers::Asked};

/// What our tools are known by together.
const SERVER: &str = "ecad";

/// What a line from it comes to.
pub(super) enum Line {
    Heard(Event),
    Asked(Asked),
    /// Nothing for us.
    Other,
}

/// Starts it with our tools and no others: not its own, not those the user has set up, and no settings of a project.
pub(super) fn arguments(instructions: &str) -> Vec<String> {
    let servers = json!({ "mcpServers": { SERVER: { "type": "sdk", "name": SERVER } } });
    let allowed = format!("mcp__{SERVER}");
    let all = [
        "--print",
        "--verbose",
        "--input-format=stream-json",
        "--output-format=stream-json",
        "--include-partial-messages",
        "--no-session-persistence",
        "--no-chrome",
        "--strict-mcp-config",
        "--tools",
        "",
        "--setting-sources",
        "",
        "--mcp-config",
        &servers.to_string(),
        "--allowedTools",
        &allowed,
        "--system-prompt",
        instructions,
    ];
    all.map(str::to_owned).to_vec()
}

pub(super) fn hello() -> Value {
    json!({
        "type": "control_request",
        "request_id": "hello",
        "request": { "subtype": "initialize", "hooks": null, "sdkMcpServers": [SERVER] },
    })
}

pub(super) fn said(words: &str) -> Value {
    json!({
        "type": "user",
        "message": { "role": "user", "content": words },
        "parent_tool_use_id": null,
        "session_id": "",
    })
}

pub(super) fn stop() -> Value {
    json!({ "type": "control_request", "request_id": "stop", "request": { "subtype": "interrupt" } })
}

/// Reads a line. What it doesn't know it leaves out, as each version of the program says more.
pub(super) fn read(line: &str) -> Line {
    let Ok(line) = serde_json::from_str::<Value>(line) else {
        return Line::Other;
    };
    match line["type"].as_str() {
        Some("control_request") => Asked::read(&line).map_or(Line::Other, Line::Asked),
        Some("stream_event") => words(&line["event"]).map_or(Line::Other, Line::Heard),
        Some("assistant") if line["error"] == "authentication_failed" => Line::Heard(Event::SignedOut),
        Some("result") => Line::Heard(end(&line)),
        _ => Line::Other,
    }
}

fn words(event: &Value) -> Option<Event> {
    match event["type"].as_str()? {
        "content_block_start" if event["content_block"]["type"] == "text" => Some(Event::Paragraph),
        "content_block_delta" => Some(Event::Words(event["delta"]["text"].as_str()?.to_owned())),
        _ => None,
    }
}

/// How an answer ended. One that was stopped counts as an error there, but not here.
fn end(line: &Value) -> Event {
    let is_stopped = line["terminal_reason"]
        .as_str()
        .is_some_and(|why| why.starts_with("aborted"));
    if line["is_error"] != true || is_stopped {
        return Event::Done;
    }
    let listed = line["errors"].as_array().and_then(|all| all.first());
    let why = line["result"].as_str().or(listed.and_then(Value::as_str));
    Event::Failed(why.unwrap_or("Claude Code couldn't answer.").to_owned())
}
