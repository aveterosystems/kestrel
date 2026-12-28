//! What an agent asks of our tools by the Model Context Protocol, and what it gets back. How a message comes and goes is
//! up to each agent.

use serde_json::{Value, json};

use super::use_tool;
use crate::{Answer, Tool, Tools};

/// What the agents know our tools by.
pub(super) const SERVER: &str = "ecad";

/// The answer to a message. Using a tool can take long.
pub(super) fn answer(tools: &dyn Tools, message: &Value) -> Value {
    let given = &message["params"];
    let result = match message["method"].as_str() {
        Some("initialize") => Some(json!({
            "protocolVersion": given["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
        })),
        Some("tools/list") => {
            let all: Vec<Value> = tools.list().iter().map(Tool::written).collect();
            Some(json!({ "tools": all }))
        }
        Some("tools/call") => Some(used(tools, given)),
        Some("ping") => Some(json!({})),
        // Something that is only told.
        Some(told) if told.starts_with("notifications/") => Some(json!({})),
        _ => None,
    };
    let mut answer = json!({ "jsonrpc": "2.0", "id": message.get("id").cloned().unwrap_or(json!(0)) });
    match result {
        Some(result) => answer["result"] = result,
        None => answer["error"] = json!({ "code": -32601, "message": "There is no such method." }),
    }
    answer
}

fn used(tools: &dyn Tools, given: &Value) -> Value {
    let answer = use_tool(tools, given["name"].as_str().unwrap_or_default(), &given["arguments"]);
    let is_error = answer.is_err();
    let answer = answer.unwrap_or_else(Answer::from);
    json!({ "content": answer.written(), "isError": is_error })
}
