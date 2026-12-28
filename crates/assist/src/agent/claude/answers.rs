//! What Claude Code asks of our tools. It packs the messages of the protocol into its own lines.

use serde_json::{Value, json};

use crate::{Tools, agent::protocol};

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

    /// The line that answers it. Using a tool can take long.
    pub(super) fn answered(&self, tools: &dyn Tools) -> Value {
        let answer = protocol::answer(tools, &self.message);
        json!({
            "type": "control_response",
            "response": { "subtype": "success", "request_id": self.request, "response": { "mcp_response": answer } },
        })
    }
}
