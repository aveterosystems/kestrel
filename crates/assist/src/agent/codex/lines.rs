//! What is written to Codex, a line of JSON at a time: requests by JSON-RPC, each with an id that says what it is for.

use serde_json::{Value, json};

use crate::{Tool, agent::Start};

/// The command that has it listen to lines of JSON.
pub(crate) const SERVER: &str = "app-server";

pub(super) const HELLO: &str = "hello";
pub(super) const THREAD: &str = "thread";
pub(super) const TURN: &str = "turn";

pub(crate) fn request(id: &str, method: &str, params: &Value) -> Value {
    json!({ "id": id, "method": method, "params": params })
}

/// Threads without its own tools are among what it still calls experimental.
pub(crate) fn hello() -> Value {
    let client = json!({ "name": "ecad", "title": "ecad", "version": env!("CARGO_PKG_VERSION") });
    let params = json!({ "clientInfo": client, "capabilities": { "experimentalApi": true } });
    request(HELLO, "initialize", &params)
}

pub(crate) fn greeted() -> Value {
    json!({ "method": "initialized" })
}

/// Starts it with our tools and no others: not its own, not those the user has set up, and no instructions of theirs.
pub(super) fn thread(start: &Start) -> Value {
    let tools: Vec<Value> = start.tools.list().iter().map(tool).collect();
    let mut params = json!({
        "baseInstructions": start.instructions,
        "developerInstructions": "",
        "dynamicTools": tools,
        "isolatedDynamicTools": true,
        "ephemeral": true,
        "environments": [],
        "sandbox": "read-only",
        "approvalPolicy": "never",
        "config": { "web_search": "disabled" },
    });
    if let Some(model) = &start.choice.model {
        params["model"] = json!(model);
    }
    request(THREAD, "thread/start", &params)
}

fn tool(tool: &Tool) -> Value {
    json!({
        "type": "function",
        "name": tool.name,
        "description": tool.about,
        "inputSchema": { "type": "object", "properties": tool.takes, "required": tool.needs },
    })
}

/// `effort` is as much as the model takes by itself without one.
pub(super) fn turn(thread: &str, id: &str, words: &str, effort: Option<&str>) -> Value {
    let mut params = json!({
        "threadId": thread,
        "clientUserMessageId": id,
        "input": [{ "type": "text", "text": words }],
        "summary": "auto",
    });
    if let Some(effort) = effort {
        params["effort"] = json!(effort);
    }
    request(TURN, "turn/start", &params)
}

/// It reads this after the step it is at.
pub(super) fn steer(thread: &str, turn: &str, id: &str, words: &str) -> Value {
    let params = json!({
        "threadId": thread,
        "expectedTurnId": turn,
        "clientUserMessageId": id,
        "input": [{ "type": "text", "text": words }],
    });
    request("steer", "turn/steer", &params)
}

pub(super) fn interrupt(thread: &str, turn: &str) -> Value {
    request("stop", "turn/interrupt", &json!({ "threadId": thread, "turnId": turn }))
}
