//! The lines are as version 1.5.30 says them, without what isn't read here.

use std::{
    fs,
    ops::{Deref, DerefMut},
    sync::Arc,
};

use super::*;
use crate::{
    Choice, Kind, Tools,
    agent::{Event, Phase, tests::Counter},
    new_id,
};

/// With a folder that goes when the test is over.
struct Trial(Option<Gemini>, PathBuf);

impl Drop for Trial {
    fn drop(&mut self) {
        // It writes nothing there once it is dropped.
        self.0 = None;
        fs::remove_dir_all(&self.1).unwrap();
    }
}

impl Deref for Trial {
    type Target = Gemini;

    fn deref(&self) -> &Gemini {
        self.0.as_ref().unwrap()
    }
}

impl DerefMut for Trial {
    fn deref_mut(&mut self) -> &mut Gemini {
        self.0.as_mut().unwrap()
    }
}

fn gemini(choice: Choice) -> Trial {
    let folder = std::env::temp_dir().join(format!("ecad-gemini-{}", new_id()));
    let made = Gemini::new(Start {
        kind: Kind::Gemini,
        program: "/nowhere/agy".into(),
        instructions: "Be brief.".to_owned(),
        tools: Arc::new(Counter),
        session: None,
        choice,
        may_search: false,
        log: None,
        home: Some(folder.clone()),
    });
    let made = made.unwrap_or_else(|why| panic!("{why:?}"));
    Trial(Some(made), folder)
}

/// What it hears, and the names of what it writes with the words in it.
fn read(gemini: &mut Gemini, line: &Value) -> (Vec<Event>, Vec<String>) {
    let (mut events, mut written) = (vec![], vec![]);
    for heard in gemini.read(&line.to_string()) {
        match heard {
            Heard::Event(event) => events.push(event),
            Heard::Reply(line) => written.extend(in_short(&[line])),
            Heard::Over(why) => events.push(Event::Ended(why)),
            Heard::Use(_) => panic!("our tools are used over HTTP"),
        }
    }
    (events, written)
}

fn in_short(lines: &[Value]) -> Vec<String> {
    let one = |line: &Value| {
        let given = &line["params"];
        let words = given["prompt"][0]["text"].as_str().or(given["value"].as_str());
        let words = words.or(line["result"]["outcome"]["optionId"].as_str());
        let method = line["method"].as_str().unwrap_or("answer");
        format!("{method} {}", words.unwrap_or_default()).trim().to_owned()
    };
    lines.iter().map(one).collect()
}

fn told(update: Value) -> Value {
    json!({ "method": "session/update", "params": { "sessionId": "s", "update": update } })
}

fn words(message: &str, text: &str) -> Value {
    let content = json!({ "type": "text", "text": text });
    told(json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": content }))
}

fn result(id: &str, reason: &str) -> Value {
    json!({ "id": id, "result": { "stopReason": reason } })
}

fn begun() -> Value {
    json!({ "id": "session", "result": { "sessionId": "s" } })
}

fn taken(id: &str) -> [Event; 2] {
    [Event::Taken(id.to_owned()), Event::Phase(Phase::Asked)]
}

/// Those of the lines, one after the other.
fn read_all(gemini: &mut Gemini, lines: &[Value]) -> Vec<Event> {
    lines.iter().flat_map(|line| read(gemini, line).0).collect()
}

/// One that has a conversation and nothing to do.
fn ready() -> Trial {
    let mut gemini = gemini(Choice::default());
    gemini.greet();
    read(&mut gemini, &json!({ "id": "hello", "result": {} }));
    assert_eq!(read(&mut gemini, &begun()), (vec![], vec![]));
    gemini
}

#[test]
fn it_begins_with_our_tools_and_the_choice() {
    let mut gemini = gemini(Choice {
        model: Some("gemini-4-neon".to_owned()),
        effort: Some("low".to_owned()),
    });
    assert_eq!(in_short(&gemini.greet()), ["initialize"]);
    // Whoever is quick asks before it is ready.
    assert!(gemini.say("1", "How many vias?").is_empty());
    let heard = gemini.read(r#"{"id":"hello","result":{}}"#);
    let [Heard::Reply(session)] = &heard[..] else {
        panic!("it isn't given a conversation");
    };
    let given = &session["params"];
    let (server, own) = (&given["mcpServers"][0], &given["_meta"]["antigravity"]);
    assert_eq!(server["url"], gemini.tools.link());
    assert_eq!(server["headers"][0]["value"], gemini.tools.allowed());
    assert_eq!(
        (&own["eagerMcpServers"][0], &server["name"]),
        (&json!("ecad"), &json!("ecad"))
    );
    assert_eq!(own["systemPrompt"]["append"], "Be brief.");
    let mut begun = begun();
    let offered = json!([{ "value": "gemini-4-neon", "name": "Gemini Neon" }]);
    begun["result"]["configOptions"] = json!([{ "id": "model", "currentValue": "other", "options": offered }]);
    let (events, model) = read(&mut gemini, &begun);
    assert_eq!(events, [Event::Model("Gemini Neon".to_owned())]);
    assert_eq!(model, ["session/set_config_option gemini-4-neon"]);
    let chosen = json!({ "id": "choice", "result": {} });
    assert_eq!(read(&mut gemini, &chosen).1, ["session/set_config_option low"]);
    assert_eq!(read(&mut gemini, &chosen).1, ["session/prompt How many vias?"]);
}

#[test]
fn a_model_that_is_gone_and_a_missing_login_are_told() {
    let mut chosen = gemini(Choice {
        model: Some("gone".to_owned()),
        effort: None,
    });
    chosen.say("1", "Hello");
    read(&mut chosen, &begun());
    let refused = json!({ "id": "choice", "error": { "code": -32602, "message": "Unknown model ID: gone" } });
    assert_eq!(read(&mut chosen, &refused).0, [Event::Ended(Failure::NoModel)]);
    let mut out = gemini(Choice::default());
    let refused = json!({ "id": "session", "error": { "code": -32000, "message": "Authentication required" } });
    assert_eq!(read(&mut out, &refused).0, [Event::Ended(Failure::SignedOut)]);
}

#[test]
fn an_answer_is_heard_as_it_comes() {
    let mut gemini = ready();
    assert_eq!(in_short(&gemini.say("1", "Hi")), ["session/prompt Hi"]);
    let early = told(json!({ "sessionUpdate": "usage_update", "used": 0 }));
    assert_eq!(read(&mut gemini, &early).0, []);
    let tool =
        |status: &str| told(json!({ "sessionUpdate": "tool_call_update", "name": "mcp_ecad_count", "status": status }));
    let heard = read_all(
        &mut gemini,
        &[
            told(json!({ "sessionUpdate": "agent_thought_chunk", "content": { "text": "Hm" } })),
            tool("in_progress"),
            tool("completed"),
            words("step-1", "One"),
            words("step-1", " more"),
            words("step-2", "Next"),
            result("1", "end_turn"),
        ],
    );
    let said = |text: &str| Event::Words(text.to_owned());
    let mut wanted = taken("1").to_vec();
    wanted.extend([
        Event::Thought("Hm".to_owned()),
        Event::Phase(Phase::Asked),
        Event::Paragraph,
        said("One"),
        said(" more"),
        Event::Paragraph,
        said("Next"),
        Event::Done { is_stopped: false },
    ]);
    assert_eq!(heard, wanted);
}

/// The answer to the first goes on under the second, so there is one end to both.
#[test]
fn what_is_said_meanwhile_joins_the_answer() {
    let mut gemini = ready();
    gemini.say("1", "Hi");
    read(&mut gemini, &words("a", "One"));
    assert_eq!(in_short(&gemini.say("2", "And?")), ["session/prompt And?"]);
    assert_eq!(read(&mut gemini, &result("1", "end_turn")).0, []);
    let heard = read_all(&mut gemini, &[words("b", "Two"), result("2", "end_turn")]);
    let mut wanted = taken("2").to_vec();
    wanted.extend([
        Event::Paragraph,
        Event::Words("Two".to_owned()),
        Event::Done { is_stopped: false },
    ]);
    assert_eq!(heard, wanted);
}

#[test]
fn a_stop_drops_what_is_unread_and_the_next_waits_for_it() {
    let mut gemini = ready();
    assert!(gemini.stop().is_empty(), "there is nothing to stop");
    gemini.say("1", "Hi");
    read(&mut gemini, &words("a", "One"));
    gemini.say("2", "And?");
    assert_eq!(in_short(&gemini.stop()), ["session/cancel"]);
    assert!(gemini.say("3", "Something else").is_empty());
    assert_eq!(read(&mut gemini, &result("1", "cancelled")), (vec![], vec![]));
    let dropped = vec![Event::Dropped("2".to_owned()), Event::Done { is_stopped: true }];
    let next = vec!["session/prompt Something else".to_owned()];
    assert_eq!(read(&mut gemini, &result("2", "cancelled")), (dropped, next));
}

#[test]
fn a_stop_before_it_is_ready_leaves_nothing_to_ask() {
    let mut gemini = gemini(Choice::default());
    gemini.say("1", "Hi");
    assert!(gemini.stop().is_empty());
    let dropped = vec![Event::Dropped("1".to_owned()), Event::Done { is_stopped: true }];
    assert_eq!(read(&mut gemini, &begun()), (dropped, vec![]));
    assert_eq!(in_short(&gemini.say("2", "Hi")), ["session/prompt Hi"]);
}

#[test]
fn a_failure_is_told_once_and_not_as_an_answer() {
    let mut gemini = ready();
    gemini.say("1", "Hi");
    let why = "⚠ agent executor error: RESOURCE_EXHAUSTED (code 429)";
    let heard = read_all(&mut gemini, &[words("a", why), result("1", "end_turn")]);
    let limit = Event::Failed(Failure::Limit { ends: None });
    let mut wanted = taken("1").to_vec();
    wanted.push(limit.clone());
    assert_eq!(heard, wanted);
    // The next question starts afresh.
    gemini.say("2", "Hi");
    let done = Event::Done { is_stopped: false };
    assert_eq!(read(&mut gemini, &result("2", "end_turn")).0.last(), Some(&done));
    gemini.say("3", "Hi");
    assert_eq!(read(&mut gemini, &result("3", "refusal")).0.last(), Some(&limit));
}

/// Without the file that locks it, the program runs as its usual agent, which has a terminal and files.
#[test]
fn a_tool_of_its_own_ends_the_conversation() {
    let ask = |name: Value| {
        let options =
            json!([{ "optionId": "deny", "kind": "reject_once" }, { "optionId": "allow", "kind": "allow_once" }]);
        let given = json!({ "toolCall": { "name": name }, "options": options });
        json!({ "id": "1", "method": "session/request_permission", "params": given })
    };
    let mut gemini = ready();
    for ours in ["mcp_ecad_count", "list_resources"] {
        assert_eq!(
            read(&mut gemini, &ask(json!(ours))),
            (vec![], vec!["answer allow".to_owned()])
        );
    }
    gemini.say("1", "Hi");
    for other in [
        json!("run_command"),
        json!("mcp_other_count"),
        json!("mcp_ecadx"),
        Value::Null,
    ] {
        let used = told(json!({ "sessionUpdate": "tool_call", "name": other, "status": "in_progress" }));
        for line in [ask(other), used] {
            let (events, written) = read(&mut gemini, &line);
            assert!(
                matches!(events[..], [Event::Ended(Failure::OwnTool(_))]),
                "{line} {events:?}"
            );
            assert_eq!(written, [""; 0]);
        }
    }
}

/// The tool goes on once the pictures are part of the answer, which is when that goes on under them.
#[test]
fn pictures_join_the_answer_before_the_tool_is_done() {
    let mut gemini = ready();
    let (lines, written) = std::sync::mpsc::channel();
    gemini.connect(&lines);
    let way = gemini.way.clone();
    let shown = || Shown {
        tools: Arc::new(Counter),
        way: way.clone(),
    };
    let look = |shown: Shown| shown.answer("count", &json!({ "what": "vias", "seen": true })).unwrap();
    // Without an answer to join they would be a question.
    assert_eq!(look(shown()).pictures.len(), 2);
    let tool = shown();
    gemini.say("1", "Hi");
    let tool = std::thread::spawn(move || look(tool));
    let message: Value = written.recv().unwrap();
    let given = message["params"]["prompt"].as_array().unwrap();
    assert_eq!((given.len(), &given[1]["mimeType"]), (3, &json!("image/png")));
    read(&mut gemini, &words("a", "One"));
    assert!(!tool.is_finished());
    assert_eq!(read(&mut gemini, &result("1", "end_turn")).0, []);
    let answer = tool.join().unwrap();
    assert!(answer.pictures.is_empty() && answer.text.starts_with("vias: 183"));
    // The user knows nothing of that message.
    let end = result(message["id"].as_str().unwrap(), "end_turn");
    assert_eq!(read(&mut gemini, &end).0, [Event::Done { is_stopped: false }]);

    // After a stop there is nothing to wait for.
    let tool = shown();
    gemini.say("2", "Hi");
    let tool = std::thread::spawn(move || look(tool));
    let _: Value = written.recv().unwrap();
    gemini.stop();
    tool.join().unwrap();
}
