use std::{sync::mpsc, time::Duration};

use serde_json::json;

use super::*;
use crate::{Answer, StepWords, Tool};

struct Counter;

impl Tools for Counter {
    fn list(&self) -> Vec<Tool> {
        vec![Tool {
            name: "count",
            about: "How many of something the open board has.",
            takes: json!({ "what": { "type": "string" } }),
            needs: &["what"],
            changes: false,
            words: StepWords {
                running: "Counting",
                done: "Counted",
                failed: "Couldn't count",
                what: |given| given["what"].to_string(),
            },
        }]
    }

    fn call(&self, _: &str, given: &Value) -> Result<String, String> {
        match given["what"].as_str() {
            Some("vias") => Ok("vias: 183".to_owned()),
            Some("fault") => panic!("on purpose"),
            _ => Err("Nothing of the kind. Ask for vias.".to_owned()),
        }
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        let mut answer = Answer::from(self.call(name, given)?);
        if given["seen"] == true {
            answer.pictures = vec![b"\x89PNG".to_vec(), b"\x89PNG again".to_vec()];
        }
        Ok(answer)
    }
}

fn asked(message: Value) -> answers::Asked {
    let line = json!({
        "type": "control_request",
        "request_id": "7",
        "request": { "subtype": "mcp_message", "server_name": "ecad", "message": message },
    });
    match Listener::default().read(&line.to_string()) {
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
fn pictures_come_after_the_words() {
    let given = json!({ "name": "count", "arguments": { "what": "vias", "seen": true } });
    let answer = answered(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": given }));
    let content = json!([
        { "type": "text", "text": "vias: 183" },
        { "type": "image", "data": "iVBORw==", "mimeType": "image/png" },
        { "type": "image", "data": "iVBORyBhZ2Fpbg==", "mimeType": "image/png" },
    ]);
    assert_eq!(answer["result"], json!({ "content": content, "isError": false }));
}

#[test]
fn lines_become_what_happened() {
    let heard = |line: Value| match Listener::default().read(&line.to_string()) {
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
        Some(Event::Done { is_stopped: false })
    );
    let stopped =
        json!({ "type": "result", "is_error": true, "terminal_reason": "aborted_streaming", "errors": ["x"] });
    assert_eq!(heard(stopped), Some(Event::Done { is_stopped: true }));
    let status = |error: Value| json!({ "type": "system", "subtype": "api_retry", "error_status": error });
    assert_eq!(heard(status(json!(null))), Some(Event::Phase(Phase::Offline)));
    assert_eq!(heard(status(json!(529))), Some(Event::Phase(Phase::Busy)));
    // Something a later version says, and something that is no JSON.
    assert_eq!(heard(json!({ "type": "weather", "is": "fine" })), None);
    assert!(matches!(Listener::default().read("Warning: old"), Line::Other));
}

/// As version 2.1.353 said it, shortened.
#[test]
fn a_search_gives_its_addresses() {
    let search = |name: &str, id: &str| {
        let used = json!({ "type": "tool_use", "id": id, "name": name, "input": { "query": "1N4148W datasheet" } });
        json!({ "type": "assistant", "message": { "content": [used] } }).to_string()
    };
    let result = |id: &str| {
        let links = r#"Links: [{"title":"1N4148W","url":"https://www.vishay.com/en/product/86356/"},{"title":"x"}]"#;
        let said = format!("Web search results for query: \"1N4148W\"\n\n{links}\n\nA summary.");
        let result = json!({ "type": "tool_result", "tool_use_id": id, "content": said });
        json!({ "type": "user", "message": { "role": "user", "content": [result] } }).to_string()
    };
    let mut listener = Listener::default();
    let mut heard = |line: String| match listener.read(&line) {
        Line::Heard(event) => Some(event),
        _ => None,
    };
    let (id, words) = ("a".to_owned(), "1N4148W datasheet".to_owned());
    assert_eq!(
        heard(search("WebSearch", "a")),
        Some(Event::Searches { id: id.clone(), words })
    );
    assert_eq!(heard(search("mcp__ecad__count", "b")), None);
    // What our own tools gave isn't the web's.
    assert_eq!(heard(result("b")), None);
    let addresses = vec!["https://www.vishay.com/en/product/86356/".to_owned()];
    assert_eq!(heard(result("a")), Some(Event::Found { id, addresses }));
    assert_eq!(heard(result("a")), None);
}

/// The lines are as version 2.1.353 says them, without what isn't read here.
#[test]
fn a_failure_has_its_class() {
    let error = |kind: &str| json!({ "type": "assistant", "error": kind, "message": {} });
    let end = |status: Value, why: &str| {
        json!({ "type": "result", "is_error": true, "terminal_reason": "api_error", "api_error_status": status,
                "result": why })
    };
    let limit = json!({ "type": "rate_limit_event",
                        "rate_limit_info": { "status": "rejected", "resetsAt": 1_800_000_000u64 } });
    let ends = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let odd = "API Error: 400 something odd";
    // One listener for all, as what was said of one answer mustn't count for the next.
    let mut listener = Listener::default();
    let mut heard = |lines: &[Value]| {
        let all = lines.iter().map(|line| listener.read(&line.to_string()));
        match all.last() {
            Some(Line::Heard(Event::Failed(why))) => why,
            _ => panic!("no failure"),
        }
    };
    let out = [
        error("authentication_failed"),
        end(json!(null), "Not logged in · Please run /login"),
    ];
    assert_eq!(heard(&out), Failure::SignedOut);
    let used_up = [limit, error("rate_limit"), end(json!(429), "You've hit your limit")];
    assert_eq!(heard(&used_up), Failure::Limit { ends: Some(ends) });
    let too_many = [error("rate_limit"), end(json!(429), "Too many")];
    assert_eq!(heard(&too_many), Failure::Limit { ends: None });
    let offline = [error("server_error"), end(json!(null), "API Error: Connection refused")];
    assert_eq!(heard(&offline), Failure::Offline);
    assert_eq!(heard(&[error("server_error"), end(json!(529), "x")]), Failure::Busy);
    let other = Failure::Other("400 something odd".to_owned());
    assert_eq!(heard(&[error("invalid_request"), end(json!(400), odd)]), other);
    assert_eq!(heard(&[end(json!(400), odd)]), other);
    let gone = json!({ "type": "result", "is_error": true, "startup_failure_reason": "resume_target_not_found" });
    assert_eq!(heard(&[gone]), Failure::Forgotten);
    let gone = json!({ "type": "result", "is_error": true, "errors": ["No conversation found with session ID: 1"] });
    assert_eq!(heard(&[gone]), Failure::Forgotten);
    assert_eq!(
        heard(&[error("model_not_found"), end(json!(404), "x")]),
        Failure::NoModel
    );
    let unknown = "error: unknown option '--thinking-display'".to_owned();
    assert_eq!(Failure::ended(unknown), Failure::TooOld);
    assert_eq!(Failure::ended("Killed".to_owned()), Failure::Ended("Killed".to_owned()));
}

/// The figures of two answers in one conversation, as version 2.1.353 said them.
#[test]
fn what_was_taken_is_told_once_for_each_answer() {
    let end = |input: u64, output: u64, read: u64, write: u64, dollars: f64| {
        let taken = json!({ "inputTokens": input, "outputTokens": output, "cacheReadInputTokens": read,
                            "cacheCreationInputTokens": write, "costUSD": dollars });
        json!({ "type": "result", "is_error": false, "modelUsage": { "claude-opus-5-5": taken } }).to_string()
    };
    let mut listener = Listener::default();
    listener.read(&end(2, 4, 0, 12_802, 0.102504));
    assert!(matches!(listener.spent(), Some(Event::Spent(all)) if all[0].cache_write == 12_802));
    listener.read(&end(6, 9, 12_801, 12_812, 0.1052602));
    let wanted = Spent {
        model: "claude-opus-5-5".to_owned(),
        input: 6,
        output: 9,
        cache_read: 12_801,
        cache_write: 12_812,
        dollars: 0.1052602,
    };
    assert_eq!(listener.spent(), Some(Event::Spent(vec![wanted])));
    assert_eq!(listener.spent(), None);
    listener.read(&json!({ "type": "result", "is_error": false }).to_string());
    assert_eq!(listener.spent(), None);
}

/// As version 2.1.353 said it, without what isn't read here.
#[test]
fn a_message_sent_while_it_works_is_read_between_two_steps() {
    let recorded = include_str!("steered.jsonl");
    let heard: Vec<Event> = recorded
        .lines()
        .filter_map(|line| match Listener::default().read(line) {
            Line::Heard(event) => Some(event),
            _ => None,
        })
        .collect();
    let id = |n: u8| {
        format!(
            "{n}{n}{n}{n}{n}{n}{n}{n}-{n}{n}{n}{n}-4{n}{n}{n}-8{n}{n}{n}-{}",
            n.to_string().repeat(12)
        )
    };
    let wanted = [
        Event::Taken(id(1)),
        Event::Phase(Phase::Asked),
        Event::Phase(Phase::Thinking),
        Event::Taken(id(2)),
        Event::Phase(Phase::Asked),
        Event::Phase(Phase::Thinking),
        Event::Paragraph,
        Event::Words("B".to_owned()),
        Event::Words("ANANA".to_owned()),
        Event::Done { is_stopped: false },
    ];
    assert_eq!(heard, wanted);
}

#[test]
fn it_is_started_with_the_session_and_the_choice() {
    let start = |session: Option<bool>, model: Option<&str>, may_search| {
        let start = Start {
            program: "claude".into(),
            instructions: "Be brief.".to_owned(),
            tools: Arc::new(Counter),
            session: session.map(|is_old| Session {
                folder: "/nowhere".into(),
                id: "7".to_owned(),
                is_old,
            }),
            choice: Choice {
                model: model.map(str::to_owned),
                effort: None,
            },
            may_search,
        };
        lines::arguments(&start).join(" ")
    };
    let given = |session, model| start(session, model, false);
    assert!(given(None, None).ends_with("--system-prompt Be brief. --no-session-persistence"));
    assert!(given(Some(false), Some("opus")).ends_with("--session-id 7 --model opus"));
    assert!(given(Some(true), None).ends_with("--resume 7"));
    // None of its own tools, or the search alone.
    let (without, with) = (given(None, None), start(None, None, true));
    assert!(without.contains("--tools  --setting") && without.contains("--allowedTools mcp__ecad --"));
    assert!(with.contains("--tools WebSearch --setting") && with.contains("--allowedTools mcp__ecad,WebSearch --"));
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let start = Start {
        program: "/nowhere/claude".into(),
        instructions: String::new(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        may_search: false,
    };
    assert_eq!(Agent::start(start, |_| {}).err(), Some(Failure::Missing));
}

/// It ends without reading anything, as Claude Code does when it can't go on with a conversation.
#[cfg(unix)]
#[test]
fn a_program_that_has_ended_still_says_so() {
    let (send, heard) = mpsc::channel();
    let start = Start {
        program: "false".into(),
        instructions: String::new(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        may_search: false,
    };
    let agent = Agent::start(start, move |event| drop(send.send(event))).unwrap();
    let ended = heard.recv_timeout(Duration::from_secs(10)).unwrap();
    agent.say(&new_id(), "Anyone there?");
    assert_eq!(ended, Event::Ended(Failure::Ended(String::new())));
}

/// Takes a little of the account that is signed in on this computer.
#[test]
#[ignore = "needs Claude Code, signed in"]
fn the_real_program_uses_our_tool_and_nothing_else() {
    let (send, heard) = mpsc::channel();
    let start = Start {
        program: crate::account::find().expect("Claude Code is not installed"),
        instructions: "Answer in one line, from the tools.".to_owned(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        may_search: false,
    };
    let agent = Agent::start(start, move |event| drop(send.send(event))).unwrap();
    let answer = |words: &str| {
        agent.say(&new_id(), words);
        let mut said = String::new();
        loop {
            match heard.recv_timeout(Duration::from_secs(60)).unwrap() {
                Event::Words(more) => said += &more,
                Event::Done { .. } => return said,
                Event::Paragraph | Event::Phase(_) | Event::Thought(_) | Event::Taken(_) => {}
                other => panic!("{other:?}"),
            }
        }
    };
    assert!(answer("How many vias does the board have?").contains("183"));
    let tools = answer("List the exact names of all tools you have, nothing else.");
    assert!(tools.contains("count") && !tools.contains("Bash"), "{tools}");
}
