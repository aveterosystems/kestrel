//! Talking to Codex, by its app server, the way its own editor extensions do.
//!
//! Its threads are isolated: they have our instructions and our tools, and nothing of its own or of what the user has
//! set up. It keeps no copy of them, so it is told what was said when a conversation is gone on with.
//!
//! - `lines`: what is written to it; `turns`: what it has read, and what it works on
//! - `heard`: what it says while it works; `trouble`: why there is no answer
//! - `answers`: what it asks of our tools, and what it gets back; `models`: which models it offers

mod answers;
mod heard;
pub(crate) mod lines;
pub(super) mod models;
#[cfg(test)]
mod tests;
mod trouble;
mod turns;

use std::process::Command;

use serde_json::Value;

use super::{Event, Failure, Heard, Speaker, Start, models::name_of};
use trouble::Trouble;
use turns::Turns;

pub(super) struct Codex {
    /// What a thread is started with, until that is done.
    thread: Value,
    turns: Turns,
    trouble: Trouble,
}

impl Codex {
    pub fn new(start: Start) -> Self {
        Self {
            thread: lines::thread(&start),
            turns: Turns::new(start.choice.effort),
            trouble: Trouble::default(),
        }
    }

    /// What it answers to a line of ours.
    fn answered(&mut self, id: &str, line: &Value) -> Vec<Heard> {
        let failed = line.get("error").map(|error| self.trouble.read(error));
        match (id, failed) {
            (lines::HELLO, None) => vec![
                Heard::Reply(lines::greeted()),
                Heard::Reply(std::mem::take(&mut self.thread)),
            ],
            (lines::THREAD, None) => self.thread_started(&line["result"]),
            // Without a thread it can be asked nothing, so another try needs it to be started anew.
            (lines::HELLO | lines::THREAD, Some(why)) => vec![Heard::Over(why)],
            (lines::TURN, Some(why)) => {
                let mut heard = self.turns.drop_all();
                heard.push(Heard::Event(Event::Failed(why)));
                heard
            }
            // What couldn't be added to an answer is asked when that has ended.
            _ => vec![],
        }
    }

    /// Goes on only if it says itself that it has none of its own tools. An older one leaves out what it doesn't know.
    fn thread_started(&mut self, result: &Value) -> Vec<Heard> {
        match (result["isolatedDynamicTools"] == true, result["thread"]["id"].as_str()) {
            (true, Some(id)) => {
                let model = result["model"].as_str().map(|id| Event::Model(name_of(id)));
                let mut heard: Vec<Heard> = model.map(Heard::Event).into_iter().collect();
                heard.extend(self.turns.begin(id));
                heard
            }
            _ => {
                let mut heard = self.turns.drop_all();
                heard.push(Heard::Event(Event::Failed(Failure::TooOld)));
                heard
            }
        }
    }

    fn told(&mut self, what: &str, given: &Value) -> Vec<Heard> {
        match what {
            "turn/started" => self.turns.started(&given["turn"]),
            "turn/completed" => {
                let why = self.trouble.read(&given["turn"]["error"]);
                self.turns.completed(&given["turn"], why)
            }
            "item/started" if given["item"]["type"] == "userMessage" => {
                self.turns.taken(given["item"]["clientId"].as_str().unwrap_or_default())
            }
            "account/rateLimits/updated" => {
                self.trouble.limits(&given["rateLimits"]);
                vec![]
            }
            "error" if given["willRetry"] == true => vec![Heard::Event(Event::Phase(trouble::phase(&given["error"])))],
            _ => heard::heard(what, given).map(Heard::Event).into_iter().collect(),
        }
    }
}

impl Speaker for Codex {
    fn prepare(&self, command: &mut Command) {
        command.arg(lines::SERVER);
    }

    fn greet(&mut self) -> Vec<Value> {
        vec![lines::hello()]
    }

    fn say(&mut self, id: &str, words: &str) -> Vec<Value> {
        self.turns.say(id, words)
    }

    fn stop(&mut self) -> Vec<Value> {
        self.turns.stop()
    }

    fn read(&mut self, line: &str) -> Vec<Heard> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match (line["method"].as_str(), line.get("id")) {
            (Some(method), Some(_)) => vec![answers::asked(method, &line)],
            (Some(method), None) => self.told(method, &line["params"]),
            (None, Some(id)) => self.answered(id.as_str().unwrap_or_default(), &line),
            (None, None) => vec![],
        }
    }
}
