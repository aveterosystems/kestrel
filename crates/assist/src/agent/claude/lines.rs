//! What is written to Claude Code, a line of JSON at a time.
//!
//! This is how its own SDKs talk to it. Tools go through the same pipe, so no port is opened for them.

use serde_json::{Value, json};

use crate::agent::Start;

/// What our tools are known by together.
const SERVER: &str = "ecad";
/// Its own tool that searches the web.
pub(super) const SEARCH: &str = "WebSearch";

pub(super) fn arguments(start: &Start) -> Vec<String> {
    let mut all = arguments_with(if start.may_search { SEARCH } else { "" });
    let mut add = |name: &str, value: &str| all.extend([name.to_owned(), value.to_owned()]);
    add("--system-prompt", &start.instructions);
    match &start.session {
        Some(session) if session.is_old => add("--resume", &session.id),
        Some(session) => add("--session-id", &session.id),
        None => all.push("--no-session-persistence".to_owned()),
    }
    let mut add = |name: &str, value: &Option<String>| {
        if let Some(value) = value {
            all.extend([name.to_owned(), value.clone()]);
        }
    };
    add("--model", &start.choice.model);
    add("--effort", &start.choice.effort);
    all
}

/// Starts it with our tools and no others: not its own, not those the user has set up, and no settings of a project.
pub(super) fn usual_arguments() -> Vec<String> {
    arguments_with("")
}

/// The same with one of its own tools, or none.
fn arguments_with(own: &str) -> Vec<String> {
    let servers = json!({ "mcpServers": { SERVER: { "type": "sdk", "name": SERVER } } });
    let allowed = match own {
        "" => format!("mcp__{SERVER}"),
        own => format!("mcp__{SERVER},{own}"),
    };
    let all = [
        "--print",
        "--verbose",
        "--input-format=stream-json",
        "--output-format=stream-json",
        "--include-partial-messages",
        "--thinking-display=summarized",
        "--no-chrome",
        "--strict-mcp-config",
        "--tools",
        own,
        "--setting-sources",
        "",
        "--mcp-config",
        &servers.to_string(),
        "--allowedTools",
        &allowed,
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

/// While it works, it reads this after the step it is at. When no step follows, it answers it as the next question.
pub(super) fn said(id: &str, words: &str) -> Value {
    json!({
        "type": "user",
        "uuid": id,
        "priority": "next",
        "message": { "role": "user", "content": words },
        "parent_tool_use_id": null,
        "session_id": "",
    })
}

/// Without `cancel_queued` it would go straight on to what is still waiting to be read.
pub(super) fn stop() -> Value {
    json!({
        "type": "control_request",
        "request_id": "stop",
        "request": { "subtype": "interrupt", "cancel_queued": true },
    })
}
