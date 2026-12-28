use std::{sync::mpsc, time::Duration};

use serde_json::json;

use super::*;
use crate::{Answer, StepWords, Tool};

/// Stands in for the tools of the window.
pub(crate) struct Counter;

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

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let start = Start {
        kind: Kind::Claude,
        program: "/nowhere/claude".into(),
        instructions: String::new(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        home: None,
        may_search: false,
        log: None,
    };
    assert_eq!(Agent::start(start, |_| {}).err(), Some(Failure::Missing));
}

/// It ends without reading anything, as Claude Code does when it can't go on with a conversation.
#[cfg(unix)]
#[test]
fn a_program_that_has_ended_still_says_so() {
    let (send, heard) = mpsc::channel();
    let start = Start {
        kind: Kind::Claude,
        program: "false".into(),
        instructions: String::new(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        home: None,
        may_search: false,
        log: None,
    };
    let agent = Agent::start(start, move |event| drop(send.send(event))).unwrap();
    let ended = heard.recv_timeout(Duration::from_secs(10)).unwrap();
    agent.say(&new_id(), "Anyone there?");
    assert_eq!(ended, Event::Ended(Failure::Ended(String::new())));
}

/// Takes a little of the accounts that are signed in on this computer.
#[test]
#[ignore = "needs Claude Code, signed in"]
fn claude_code_uses_our_tool_and_nothing_else() {
    uses_our_tool_and_nothing_else(Kind::Claude);
}

#[test]
#[ignore = "needs Codex, signed in"]
fn codex_uses_our_tool_and_nothing_else() {
    uses_our_tool_and_nothing_else(Kind::Codex);
}

/// `ECAD_ANTIGRAVITY` is a folder that it is signed in to, as the app has one beside its settings.
#[test]
#[ignore = "needs Antigravity, signed in"]
fn antigravity_uses_our_tool_and_nothing_else() {
    uses_our_tool_and_nothing_else(Kind::Gemini);
}

fn uses_our_tool_and_nothing_else(kind: Kind) {
    let (send, heard) = mpsc::channel();
    let start = Start {
        kind,
        program: crate::find(kind).expect("it is installed"),
        instructions: "Answer in one line, from the tools.".to_owned(),
        tools: Arc::new(Counter),
        session: None,
        choice: Choice::default(),
        home: std::env::var_os("ECAD_ANTIGRAVITY").map(PathBuf::from),
        may_search: false,
        log: None,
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
                Event::Calls(_) | Event::CallGrew(_) => {}
                other => panic!("{other:?}"),
            }
        }
    };
    assert!(answer("How many vias does the board have?").contains("183"));
    let tools = answer("List the exact names of all tools you have, nothing else.");
    assert!(
        tools.contains("count") && !tools.contains("Bash") && !tools.contains("exec"),
        "{tools}"
    );
}
