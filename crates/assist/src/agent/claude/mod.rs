//! Talking to Claude Code, the way its own SDKs do.
//!
//! - `lines`: what is written to it; `heard`: what it says; `trouble`: why there is no answer
//! - `answers`: what it asks of our tools, and what it gets back
//! - `models`: which models it offers; `spent`: the tokens it took of them

mod answers;
mod heard;
mod lines;
pub(super) mod models;
mod spent;
#[cfg(test)]
mod tests;
mod trouble;

use std::process::Command;

use serde_json::Value;

use super::{Heard, Speaker, Start};
use heard::{Line, Listener};

pub(super) struct Claude {
    arguments: Vec<String>,
    listener: Listener,
}

impl Claude {
    pub fn new(start: Start) -> Self {
        Self {
            arguments: lines::arguments(&start),
            listener: Listener::default(),
        }
    }
}

impl Speaker for Claude {
    fn prepare(&self, command: &mut Command) {
        command.args(&self.arguments);
    }

    fn greet(&mut self) -> Vec<Value> {
        vec![lines::hello()]
    }

    fn say(&mut self, id: &str, words: &str) -> Vec<Value> {
        vec![lines::said(id, words)]
    }

    fn stop(&mut self) -> Vec<Value> {
        vec![lines::stop()]
    }

    fn read(&mut self, line: &str) -> Vec<Heard> {
        match self.listener.read(line) {
            Line::Heard(event) => {
                let spent = self.listener.spent();
                spent.into_iter().chain([event]).map(Heard::Event).collect()
            }
            Line::Asked(asked) => vec![Heard::Use(Box::new(move |tools| asked.answered(tools)))],
            Line::Other => vec![],
        }
    }
}
