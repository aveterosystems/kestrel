//! What the agent asks of our tools, by the Model Context Protocol, and what it gets back.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde_json::{Value, json};

use crate::{Tool, Tools};

/// A question about our tools that has to be answered.
pub(super) struct Asked {
    /// Which line this is the answer to.
    request: Value,
    message: Value,
}

impl Asked {
    pub(super) fn read(line: &Value) -> Option<Self> {
        let request = &line["request"];
        (request["subtype"] == "mcp_message").then(|| Self {
            request: line["request_id"].clone(),
            message: request["message"].clone(),
        })
    }

    /// The tool that is to be used, and what with.
    fn used(&self) -> Option<(String, Value)> {
        let given = &self.message["params"];
        (self.message["method"] == "tools/call").then(|| {
            (
                given["name"].as_str().unwrap_or_default().to_owned(),
                given["arguments"].clone(),
            )
        })
    }

    /// The line that answers it. Using a tool can take long.
    pub(super) fn answered(&self, tools: &dyn Tools) -> Value {
        let result = match self.message["method"].as_str() {
            Some("initialize") => Some(json!({
                "protocolVersion": self.message["params"]["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ecad", "version": env!("CARGO_PKG_VERSION") },
            })),
            Some("tools/list") => {
                let all: Vec<Value> = tools.list().iter().map(Tool::written).collect();
                Some(json!({ "tools": all }))
            }
            Some("tools/call") => self.used().map(|(name, given)| use_tool(tools, &name, &given)),
            Some("ping") => Some(json!({})),
            // Something that is only told.
            Some(told) if told.starts_with("notifications/") => Some(json!({})),
            _ => None,
        };
        let mut answer = json!({ "jsonrpc": "2.0", "id": self.message.get("id").cloned().unwrap_or(json!(0)) });
        match result {
            Some(result) => answer["result"] = result,
            None => answer["error"] = json!({ "code": -32601, "message": "There is no such method." }),
        }
        json!({
            "type": "control_response",
            "response": { "subtype": "success", "request_id": self.request, "response": { "mcp_response": answer } },
        })
    }
}

/// A tool that fails takes nothing down with it, and the agent is told.
fn use_tool(tools: &dyn Tools, name: &str, given: &Value) -> Value {
    let answer = catch_unwind(AssertUnwindSafe(|| tools.call(name, given)));
    let answer = answer.unwrap_or_else(|_| Err("This tool failed. Don't use it again for this question.".to_owned()));
    let is_error = answer.is_err();
    let text = answer.unwrap_or_else(|why| why);
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}
