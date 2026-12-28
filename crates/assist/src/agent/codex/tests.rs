//! The lines are as version 0.180.0 says them, without what isn't read here.

use std::{sync::Arc, time::Duration};

use serde_json::json;

use super::*;
use crate::{
    Choice, Kind,
    agent::{Phase, tests::Counter},
};

fn codex() -> Codex {
    Codex::new(Start {
        kind: Kind::Codex,
        program: "codex".into(),
        instructions: "Be brief.".to_owned(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice {
            model: Some("gpt-5.5".to_owned()),
            effort: Some("low".to_owned()),
        },
        may_search: false,
        log: None,
        home: None,
    })
}

/// What it hears, and the names of what it writes with the words in it.
fn read(codex: &mut Codex, line: &Value) -> (Vec<Event>, Vec<String>) {
    let (mut events, mut written) = (vec![], vec![]);
    for heard in codex.read(&line.to_string()) {
        match heard {
            Heard::Event(event) => events.push(event),
            Heard::Reply(line) => written.extend(in_short(&[line])),
            Heard::Over(why) => events.push(Event::Ended(why)),
            Heard::Use(answer) => written.push(answer(&Counter).to_string()),
        }
    }
    (events, written)
}

fn in_short(lines: &[Value]) -> Vec<String> {
    let one = |line: &Value| {
        let words = line["params"]["input"][0]["text"].as_str().unwrap_or_default();
        let method = line["method"].as_str().unwrap_or("error");
        format!("{method} {words}").trim().to_owned()
    };
    lines.iter().map(one).collect()
}

fn told(method: &str, params: Value) -> Value {
    json!({ "method": method, "params": params })
}

fn begun() -> Value {
    json!({ "id": "thread", "result": { "isolatedDynamicTools": true, "thread": { "id": "t" } } })
}

fn started(turn: &str) -> Value {
    told("turn/started", json!({ "turn": { "id": turn } }))
}

fn taken(id: &str) -> Value {
    told(
        "item/started",
        json!({ "item": { "type": "userMessage", "clientId": id } }),
    )
}

fn completed(status: &str, error: Value) -> Value {
    told(
        "turn/completed",
        json!({ "turn": { "status": status, "error": error } }),
    )
}

/// One that has a thread and nothing to do.
fn ready() -> Codex {
    let mut codex = codex();
    codex.greet();
    read(&mut codex, &json!({ "id": "hello", "result": {} }));
    assert_eq!(read(&mut codex, &begun()), (vec![], vec![]));
    codex
}

#[test]
fn it_is_started_with_our_tools_and_nothing_else() {
    let mut codex = codex();
    assert_eq!(in_short(&codex.greet()), ["initialize"]);
    // Whoever is quick asks before it is ready.
    assert!(codex.say("1", "How many vias?").is_empty());
    let heard = codex.read(r#"{"id":"hello","result":{}}"#);
    let [Heard::Reply(greeted), Heard::Reply(thread)] = &heard[..] else {
        panic!("it isn't given a thread");
    };
    assert_eq!(greeted["method"], "initialized");
    let given = &thread["params"];
    assert_eq!(
        (&given["isolatedDynamicTools"], &given["ephemeral"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        (&given["baseInstructions"], &given["model"]),
        (&json!("Be brief."), &json!("gpt-5.5"))
    );
    let tool = &given["dynamicTools"][0];
    assert_eq!(
        (&tool["name"], &tool["inputSchema"]["required"]),
        (&json!("count"), &json!(["what"]))
    );
    let heard = codex.read(&begun().to_string());
    let [Heard::Reply(turn)] = &heard[..] else {
        panic!("it isn't asked");
    };
    assert_eq!(
        (&turn["method"], &turn["params"]["effort"]),
        (&json!("turn/start"), &json!("low"))
    );
    assert_eq!(turn["params"]["clientUserMessageId"], "1");
}

#[test]
fn it_says_which_model_answers() {
    let mut codex = codex();
    let mut begun = begun();
    begun["result"]["model"] = json!("gpt-5.5");
    assert_eq!(read(&mut codex, &begun).0, [Event::Model("GPT-5.5".to_owned())]);
}

/// An older one doesn't know what it was asked to leave out, and would run commands.
#[test]
fn one_with_tools_of_its_own_is_not_asked_anything() {
    let mut codex = codex();
    codex.say("1", "How many vias?");
    let old = json!({ "id": "thread", "result": { "thread": { "id": "t" } } });
    let wanted = vec![Event::Dropped("1".to_owned()), Event::Failed(Failure::TooOld)];
    assert_eq!(read(&mut codex, &old), (wanted, vec![]));
}

#[test]
fn an_answer_is_heard_as_it_comes() {
    let mut codex = ready();
    assert_eq!(
        in_short(&codex.say("1", "How many vias?")),
        ["turn/start How many vias?"]
    );
    read(&mut codex, &started("a"));
    let item = |method: &str, kind: &str| told(method, json!({ "item": { "type": kind } }));
    let delta = |method: &str, more: &str| told(method, json!({ "delta": more }));
    let lines = [
        taken("1"),
        item("item/started", "reasoning"),
        delta("item/reasoning/summaryTextDelta", "Counting"),
        item("item/completed", "dynamicToolCall"),
        item("item/started", "agentMessage"),
        delta("item/agentMessage/delta", "183"),
        told("weather/changed", json!({ "is": "fine" })),
        completed("completed", json!(null)),
    ];
    let heard: Vec<Event> = lines.iter().flat_map(|line| read(&mut codex, line).0).collect();
    let wanted = [
        Event::Taken("1".to_owned()),
        Event::Phase(Phase::Asked),
        Event::Phase(Phase::Thinking),
        Event::Thought("Counting".to_owned()),
        Event::Phase(Phase::Asked),
        Event::Paragraph,
        Event::Words("183".to_owned()),
        Event::Done { is_stopped: false },
    ];
    assert_eq!(heard, wanted);
    assert!(codex.read("Warning: old").is_empty());
}

#[test]
fn what_is_said_while_it_works_is_added_and_asked_anew_if_it_came_too_late() {
    let mut codex = ready();
    codex.say("1", "One");
    // It has no name to add to before it has started.
    assert!(codex.say("2", "Two").is_empty());
    assert_eq!(read(&mut codex, &started("a")).1, ["turn/steer Two"]);
    assert_eq!(in_short(&codex.say("3", "Three")), ["turn/steer Three"]);
    read(&mut codex, &taken("1"));
    read(&mut codex, &taken("2"));
    let late = json!({ "id": "steer", "error": { "message": "no active turn to steer" } });
    assert_eq!(read(&mut codex, &late), (vec![], vec![]));
    let (heard, written) = read(&mut codex, &completed("completed", json!(null)));
    assert_eq!(heard, [Event::Done { is_stopped: false }]);
    assert_eq!(written, ["turn/start Three"]);
}

#[test]
fn stopping_drops_what_was_said_before_and_keeps_what_comes_after() {
    let stopped = [Event::Dropped("2".to_owned()), Event::Done { is_stopped: true }];
    let mut codex = ready();
    codex.say("1", "One");
    // It hasn't started yet, so there is nothing to stop until it has.
    assert!(codex.stop().is_empty());
    assert_eq!(read(&mut codex, &started("a")).1, ["turn/interrupt"]);
    read(&mut codex, &taken("1"));
    read(&mut codex, &completed("interrupted", json!(null)));

    codex.say("1", "One");
    read(&mut codex, &started("b"));
    read(&mut codex, &taken("1"));
    codex.say("2", "Two");
    assert_eq!(in_short(&codex.stop()), ["turn/interrupt"]);
    assert!(codex.say("3", "Three").is_empty());
    let (heard, written) = read(&mut codex, &completed("interrupted", json!(null)));
    assert_eq!(
        (heard, written),
        (stopped.to_vec(), vec!["turn/start Three".to_owned()])
    );

    // Before it has a thread at all.
    let mut codex = super::tests::codex();
    codex.say("2", "Two");
    assert!(codex.stop().is_empty());
    assert_eq!(read(&mut codex, &begun()), (stopped.to_vec(), vec![]));
    // With nothing to do there is nothing to stop.
    assert!(codex.stop().is_empty());
    assert_eq!(in_short(&codex.say("4", "Four")), ["turn/start Four"]);
}

#[test]
fn tools_are_used_and_anything_else_is_refused() {
    let mut codex = ready();
    let mut used = |what: &str| {
        let given = json!({ "tool": "count", "arguments": { "what": what, "seen": true } });
        let line = json!({ "id": 7, "method": "item/tool/call", "params": given });
        serde_json::from_str::<Value>(&read(&mut codex, &line).1[0]).unwrap()
    };
    let vias = used("vias");
    assert_eq!((&vias["id"], &vias["result"]["success"]), (&json!(7), &json!(true)));
    let items = &vias["result"]["contentItems"];
    assert_eq!(items[0], json!({ "type": "inputText", "text": "vias: 183" }));
    assert_eq!(
        items[1],
        json!({ "type": "inputImage", "imageUrl": "data:image/png;base64,iVBORw==" })
    );
    assert_eq!(used("holes")["result"]["success"], false);
    // A tool with a fault in it answers as well, as the conversation would wait for ever.
    assert_eq!(used("fault")["result"]["success"], false);
    let run = json!({ "id": 8, "method": "item/commandExecution/requestApproval", "params": {} });
    let [Heard::Reply(refused)] = &codex.read(&run.to_string())[..] else {
        panic!("it isn't answered");
    };
    assert_eq!((&refused["id"], &refused["error"]["code"]), (&json!(8), &json!(-32601)));
}

#[test]
fn a_failure_has_its_class() {
    let mut codex = ready();
    let mut failed = |info: Value| {
        let error = json!({ "message": "Something odd", "codexErrorInfo": info });
        match read(&mut codex, &completed("failed", error)).0.pop() {
            Some(Event::Failed(why)) => why,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(failed(json!("unauthorized")), Failure::SignedOut);
    assert_eq!(failed(json!("modelNotFound")), Failure::NoModel);
    assert_eq!(failed(json!("serverOverloaded")), Failure::Busy);
    assert_eq!(failed(json!("usageLimitExceeded")), Failure::Limit { ends: None });
    let way = |status: Value| json!({ "responseStreamConnectionFailed": { "httpStatusCode": status } });
    assert_eq!(failed(way(json!(null))), Failure::Offline);
    assert_eq!(failed(way(json!(401))), Failure::SignedOut);
    assert_eq!(failed(way(json!(503))), Failure::Busy);
    let other = Failure::Other("Something odd".to_owned());
    assert_eq!((failed(way(json!(400))), failed(json!(null))), (other.clone(), other));

    let window = |used: u64, ends: u64| json!({ "usedPercent": used, "resetsAt": ends });
    let limits = json!({ "primary": window(100, 1_800_000_000), "secondary": window(40, 1_900_000_000) });
    read(
        &mut codex,
        &told("account/rateLimits/updated", json!({ "rateLimits": limits })),
    );
    let ends = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let error = json!({ "message": "", "codexErrorInfo": "usageLimitExceeded" });
    let heard = read(&mut codex, &completed("failed", error)).0;
    assert_eq!(heard, [Event::Failed(Failure::Limit { ends: Some(ends) })]);
    let again = told(
        "error",
        json!({ "willRetry": true, "error": { "codexErrorInfo": way(json!(null)) } }),
    );
    assert_eq!(read(&mut codex, &again).0, [Event::Phase(Phase::Offline)]);
}

/// Another question would wait for a thread that never comes.
#[test]
fn a_thread_that_could_not_begin_ends_the_conversation() {
    for id in ["hello", "thread"] {
        let mut codex = codex();
        codex.say("1", "Hi");
        let refused = json!({ "id": id, "error": { "message": "Something odd" } });
        let heard = read(&mut codex, &refused).0;
        assert_eq!(heard, [Event::Ended(Failure::Other("Something odd".to_owned()))]);
    }
}
