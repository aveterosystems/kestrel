//! What is written to Antigravity, a line of JSON at a time: requests by the Agent Client Protocol, each with an id that
//! says what it is for.

use std::path::Path;

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::agent::protocol::SERVER;

pub(crate) const HELLO: &str = "hello";
pub(crate) const SESSION: &str = "session";
pub(super) const CHOICE: &str = "choice";

/// Its options that a choice can be made for.
pub(super) const MODEL: &str = "model";
pub(super) const EFFORT: &str = "thought_level";

pub(crate) fn request(id: &str, method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub(crate) fn hello() -> Value {
    // It gets no files and no terminal from us.
    let can = json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false });
    let client = json!({ "name": "ecad", "title": "ecad", "version": env!("CARGO_PKG_VERSION") });
    let params = json!({ "protocolVersion": 1, "clientCapabilities": can, "clientInfo": client });
    request(HELLO, "initialize", &params)
}

/// A conversation without instructions or tools, to hear what the program says of itself.
pub(crate) fn bare_session(work: &Path) -> Value {
    request(SESSION, "session/new", &json!({ "cwd": work, "mcpServers": [] }))
}

/// A conversation with our tools, which are at `link` for whoever is `allowed`. Without being named, they would come
/// only when the model looks for them.
pub(super) fn session(work: &Path, instructions: &str, link: &str, allowed: &str) -> Value {
    let key = json!({ "name": "Authorization", "value": allowed });
    let server = json!({ "type": "http", "name": SERVER, "url": link, "headers": [key] });
    let own = json!({ "eagerMcpServers": [SERVER], "systemPrompt": { "append": instructions } });
    let params = json!({ "cwd": work, "mcpServers": [server], "_meta": { "antigravity": own } });
    request(SESSION, "session/new", &params)
}

pub(super) fn choice(session: &str, option: &str, value: &str) -> Value {
    let params = json!({ "sessionId": session, "configId": option, "value": value });
    request(CHOICE, "session/set_config_option", &params)
}

/// While it works, it reads this after the step it is at, and goes on with both.
pub(super) fn question(session: &str, id: &str, words: &str) -> Value {
    let words = json!({ "type": "text", "text": words });
    request(
        id,
        "session/prompt",
        &json!({ "sessionId": session, "prompt": [words] }),
    )
}

/// Pictures that a tool gave, for the answer it works on.
pub(super) fn pictures(session: &str, id: &str, tool: &str, pictures: &[Vec<u8>]) -> Value {
    let words = format!("This isn't from the user. It is what the tool {tool} gave you to look at.");
    let words = json!({ "type": "text", "text": words });
    let shown = pictures.iter().map(|png| {
        let data = BASE64_STANDARD.encode(png);
        json!({ "type": "image", "mimeType": "image/png", "data": data })
    });
    let all: Vec<Value> = std::iter::once(words).chain(shown).collect();
    request(id, "session/prompt", &json!({ "sessionId": session, "prompt": all }))
}

pub(super) fn cancel(session: &str) -> Value {
    json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } })
}
