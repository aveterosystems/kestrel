//! What is written to Claude Code, a line of JSON at a time.
//!
//! This is how its own SDKs talk to it. Tools go through the same pipe, so no port is opened for them.

use serde_json::{Value, json};

/// What our tools are known by together.
const SERVER: &str = "ecad";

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
        "--thinking-display=summarized",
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
