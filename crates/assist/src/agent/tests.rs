use std::{sync::mpsc, time::Duration};

use serde_json::json;

use super::*;
use crate::Tool;

struct Counter;

impl Tools for Counter {
    fn list(&self) -> Vec<Tool> {
        vec![Tool {
            name: "count",
            about: "How many of something the open board has.",
            takes: json!({ "what": { "type": "string" } }),
            needs: &["what"],
        }]
    }

    fn call(&self, _: &str, given: &Value) -> Result<String, String> {
        match given["what"].as_str() {
            Some("vias") => Ok("vias: 183".to_owned()),
            Some("fault") => panic!("on purpose"),
            _ => Err("Nothing of the kind. Ask for vias.".to_owned()),
        }
    }
}

fn asked(message: Value) -> answers::Asked {
    let line = json!({
        "type": "control_request",
        "request_id": "7",
        "request": { "subtype": "mcp_message", "server_name": "ecad", "message": message },
    });
    match lines::read(&line.to_string()) {
        Line::Asked(asked) => asked,
        _ => panic!("not taken as a question"),
    }
}

fn answered(message: Value) -> Value {
    let line = asked(message).answered(&Counter);
    assert_eq!(line["response"]["request_id"], "7");
    line["response"]["response"]["mcp_response"].clone()
}

#[test]
fn tools_are_listed_and_used() {
    let list = answered(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    let tool = &list["result"]["tools"][0];
    assert_eq!((&list["id"], &tool["name"]), (&json!(1), &json!("count")));
    assert_eq!(tool["inputSchema"]["required"], json!(["what"]));
    let used = |what: &str| {
        let given = json!({ "name": "count", "arguments": { "what": what } });
        answered(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": given }))["result"].clone()
    };
    assert_eq!(used("vias")["content"][0]["text"], "vias: 183");
    assert_eq!(used("vias")["isError"], false);
    assert_eq!(used("holes")["isError"], true);
    // A tool with a fault in it answers as well, as the conversation would wait for ever.
    assert_eq!(used("fault")["isError"], true);
    let unknown = answered(json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }));
    assert_eq!(unknown["error"]["code"], -32601);
}

#[test]
fn lines_become_what_happened() {
    let heard = |line: Value| match lines::read(&line.to_string()) {
        Line::Heard(event) => Some(event),
        _ => None,
    };
    let part =
        |delta: Value| json!({ "type": "stream_event", "event": { "type": "content_block_delta", "delta": delta } });
    let words = heard(part(json!({ "type": "text_delta", "text": "Two " })));
    assert_eq!(words, Some(Event::Words("Two ".to_owned())));
    assert_eq!(
        heard(part(json!({ "type": "input_json_delta", "partial_json": "{" }))),
        None
    );
    assert_eq!(
        heard(json!({ "type": "result", "is_error": false, "result": "Two" })),
        Some(Event::Done)
    );
    let stopped =
        json!({ "type": "result", "is_error": true, "terminal_reason": "aborted_streaming", "errors": ["x"] });
    assert_eq!(heard(stopped), Some(Event::Done));
    let limit = json!({ "type": "result", "is_error": true, "result": "You've hit your limit" });
    assert_eq!(heard(limit), Some(Event::Failed("You've hit your limit".to_owned())));
    let out = json!({ "type": "assistant", "error": "authentication_failed", "message": {} });
    assert_eq!(heard(out), Some(Event::SignedOut));
    // Something a later version says, and something that is no JSON.
    assert_eq!(heard(json!({ "type": "weather", "is": "fine" })), None);
    assert!(matches!(lines::read("Warning: old"), Line::Other));
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let start = Start {
        program: "/nowhere/claude".into(),
        instructions: String::new(),
        tools: Arc::new(Counter),
    };
    let why = Agent::start(start, |_| {}).err().unwrap();
    assert!(why.starts_with("Couldn't start Claude Code"), "{why}");
}

/// Takes a little of the account that is signed in on this computer.
#[test]
#[ignore = "needs Claude Code, signed in"]
fn the_real_program_uses_our_tool_and_nothing_else() {
    let (send, heard) = mpsc::channel();
    let start = Start {
        program: find().expect("Claude Code is not installed"),
        instructions: "Answer in one line, from the tools.".to_owned(),
        tools: Arc::new(Counter),
    };
    let agent = Agent::start(start, move |event| drop(send.send(event))).unwrap();
    let answer = |words: &str| {
        agent.say(words).unwrap();
        let mut said = String::new();
        loop {
            match heard.recv_timeout(Duration::from_secs(60)).unwrap() {
                Event::Words(more) => said += &more,
                Event::Done => return said,
                Event::Paragraph => {}
                other => panic!("{other:?}"),
            }
        }
    };
    assert!(answer("How many vias does the board have?").contains("183"));
    let tools = answer("List the exact names of all tools you have, nothing else.");
    assert!(tools.contains("count") && !tools.contains("Bash"), "{tools}");
}
