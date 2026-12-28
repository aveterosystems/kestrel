//! Talking to Gemini through Antigravity, by the Agent Client Protocol that it offers for windows of others.
//!
//! It runs in a folder of ours, as an agent that has none of its tools. Should it use one all the same, the conversation
//! is over. It is told what was said when a conversation is gone on with, and its own copy goes when that ends.
//!
//! - `lines`: what is written to it; `turns`: what it has read, and what it works on
//! - `pictures`: showing it what a tool gives to look at
//! - `heard`: what it says while it works; `trouble`: why there is no answer; `models`: which models it offers

mod heard;
pub(crate) mod lines;
pub(super) mod models;
mod pictures;
#[cfg(test)]
mod tests;
mod trouble;
mod turns;

use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, mpsc::Sender},
};

use serde_json::{Value, json};

use super::{Choice, Event, Failure, Heard, Speaker, Start, serving::Server};
use crate::home::Home;
use heard::{Listener, Update, is_ours};
use pictures::{Shown, Way};
use turns::Turns;

pub(super) struct Gemini {
    program: PathBuf,
    home: Home,
    instructions: String,
    choice: Choice,
    tools: Server,
    /// What the program knows the conversation by.
    session: Option<String>,
    turns: Turns,
    way: Arc<Way>,
    listener: Listener,
    /// What its words came to that weren't an answer, until its result comes.
    trouble: Option<Failure>,
}

impl Gemini {
    pub fn new(start: Start) -> Result<Self, Failure> {
        let home = Home::open(start.home.as_deref()).map_err(Failure::Other)?;
        home.forget(&start.program, None);
        let way = Arc::<Way>::default();
        let tools = Shown {
            tools: start.tools,
            way: way.clone(),
        };
        Ok(Self {
            tools: Server::start(Arc::new(tools)).map_err(|why| Failure::Other(why.to_string()))?,
            program: start.program,
            home,
            instructions: start.instructions,
            choice: start.choice,
            session: None,
            turns: Turns::default(),
            way,
            listener: Listener::default(),
            trouble: None,
        })
    }

    /// What it answers to a line of ours.
    fn answered(&mut self, id: &str, line: &Value) -> Vec<Heard> {
        let failed = line.get("error").map(trouble::read);
        match (id, failed) {
            (lines::HELLO, None) => {
                let (link, allowed) = (self.tools.link(), self.tools.allowed());
                let session = lines::session(&self.home.work(), &self.instructions, &link, &allowed);
                vec![Heard::Reply(session)]
            }
            (lines::SESSION, None) => {
                self.session = line["result"]["sessionId"].as_str().map(str::to_owned);
                let model = models::name_of(&line["result"], self.choice.model.as_deref());
                let model = model.map(|name| Heard::Event(Event::Model(name)));
                model.into_iter().chain(self.choose()).collect()
            }
            (lines::CHOICE, None) => self.choose(),
            // Without a beginning it can be asked nothing, so another try needs it to be started anew.
            (lines::CHOICE, Some(_)) => vec![Heard::Over(Failure::NoModel)],
            (lines::HELLO | lines::SESSION, Some(why)) => vec![Heard::Over(why)],
            (id, failed) if self.turns.is_asked(id) => {
                let reason = line["result"]["stopReason"].as_str();
                let limit = (reason == Some("refusal")).then(trouble::limit);
                let why = failed.or(self.trouble.take()).or(limit);
                self.turns.completed(id, reason == Some("cancelled"), why)
            }
            _ => vec![],
        }
    }

    /// Makes the choices one after the other, and then begins.
    fn choose(&mut self) -> Vec<Heard> {
        let Some(session) = self.session.as_deref() else {
            return vec![Heard::Over(Failure::TooOld)];
        };
        let model = self.choice.model.take().map(|model| (lines::MODEL, model));
        let next = model.or_else(|| self.choice.effort.take().map(|effort| (lines::EFFORT, effort)));
        match next {
            Some((option, value)) => vec![Heard::Reply(lines::choice(session, option, &value))],
            None => self.turns.begin(session),
        }
    }

    fn told(&mut self, update: &Value) -> Vec<Heard> {
        let updates = self.listener.read(update);
        // The rest it tells before it has read anything.
        let mut heard = match updates.is_empty() {
            true => vec![],
            false => self.turns.at_work(),
        };
        for update in updates {
            match update {
                Update::Event(event) => heard.push(Heard::Event(event)),
                Update::Trouble(why) => self.trouble = Some(why),
                Update::Foreign(name) => return vec![Heard::Over(Failure::OwnTool(name))],
            }
        }
        heard
    }

    /// Something it asks that has to be answered.
    fn asked(line: &Value) -> Heard {
        let id = &line["id"];
        let call = &line["params"]["toolCall"];
        if line["method"] != "session/request_permission" {
            let error = json!({ "code": -32601, "message": "There is no such method." });
            return Heard::Reply(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
        }
        if !is_ours(call) {
            return Heard::Over(Failure::OwnTool(heard::name(call)));
        }
        let options = line["params"]["options"].as_array().into_iter().flatten();
        // Only for this once, as nothing is to be kept.
        let once = options.into_iter().find(|one| one["kind"] == "allow_once");
        let outcome = match once {
            Some(once) => json!({ "outcome": "selected", "optionId": once["optionId"] }),
            None => json!({ "outcome": "cancelled" }),
        };
        Heard::Reply(json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }))
    }
}

impl Speaker for Gemini {
    fn prepare(&self, command: &mut Command) {
        self.home.converse(command);
    }

    fn greet(&mut self) -> Vec<Value> {
        vec![lines::hello()]
    }

    fn connect(&mut self, lines: &Sender<Value>) {
        self.way.connect(lines);
    }

    fn say(&mut self, id: &str, words: &str) -> Vec<Value> {
        self.with_pictures(|this| this.turns.say(id, words))
    }

    fn stop(&mut self) -> Vec<Value> {
        self.with_pictures(|this| this.turns.stop())
    }

    fn read(&mut self, line: &str) -> Vec<Heard> {
        self.with_pictures(|this| this.read_line(line))
    }
}

impl Gemini {
    /// Does something with the messages counted that the tools have sent, and lets them know how the answer stands.
    fn with_pictures<T>(&mut self, act: impl FnOnce(&mut Self) -> T) -> T {
        self.way.sent().into_iter().for_each(|id| self.turns.add(id));
        let done = act(self);
        if let Some(first) = self.turns.first() {
            self.way.joined(first);
        }
        self.way.open(self.turns.answering());
        done
    }

    fn read_line(&mut self, line: &str) -> Vec<Heard> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        match (line["method"].as_str(), line.get("id")) {
            (Some(_), Some(_)) => vec![Self::asked(&line)],
            (Some("session/update"), None) => self.told(&line["params"]["update"]),
            (Some(_), None) => vec![],
            (None, id) => self.answered(id.and_then(Value::as_str).unwrap_or_default(), &line),
        }
    }
}

impl Drop for Gemini {
    /// The program has ended by now, so its copy of the conversation can go.
    fn drop(&mut self) {
        if let Some(session) = &self.session {
            self.home.forget(&self.program, Some(session));
        }
    }
}
