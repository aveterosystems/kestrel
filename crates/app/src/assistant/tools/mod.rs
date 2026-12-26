//! What the assistant can ask of the open design. All of these only read it, and what they say comes from the same
//! engines as the panels and tables.
//!
//! - `known`: the design as it was when the question was asked, with what is already worked out of it
//! - `given`: reading what a tool was given; `writing`: names, figures and lists in an answer
//! - `overview`, `find`: what there is
//! - `parts`, `nets`, `distances`, `board_setup`: what is known of it
//! - `checks`: asking for the checks
//! - `simulate`: asking the solver; `loads`: what with, `results`: its answers in words
//! - `steps`: what each use of a tool is called in the panel

mod board_setup;
mod checks;
mod distances;
mod find;
mod given;
mod known;
mod loads;
mod nets;
mod overview;
mod parts;
mod results;
mod simulate;
mod steps;
#[cfg(test)]
mod tests;
mod writing;

use std::sync::{Arc, Mutex};

use ecad_assist::{Tool, Tools};
use serde_json::Value;

pub(super) use known::Known;
pub(super) use steps::Step;

/// The most letters an answer has. More would fill what the agent can keep in mind.
const MOST: usize = 24_000;

/// What a tool says, and the one figure of it that is worth showing in the panel. That is empty if there is none.
struct Answer {
    text: String,
    figure: String,
}

impl Answer {
    fn new(text: String) -> Self {
        let figure = String::new();
        Self { text, figure }
    }
}

type Asking = fn(&Known, &Value) -> Result<Answer, String>;

/// Every tool, with who answers it.
const ALL: [(fn() -> Tool, Asking); 8] = [
    (overview::tool, overview::answer),
    (find::tool, find::answer),
    (parts::tool, parts::answer),
    (nets::tool, nets::answer),
    (distances::tool, distances::answer),
    (board_setup::tool, board_setup::answer),
    (checks::tool, checks::answer),
    (simulate::tool, simulate::answer),
];

/// Answers the agent from the design as it was at the last question.
pub(super) struct Reader {
    pub known: Arc<Mutex<Option<Arc<Known>>>>,
    /// Told when a tool is used, and again when it is done.
    pub tell: Box<dyn Fn(Step) + Send + Sync>,
}

impl Tools for Reader {
    fn list(&self) -> Vec<Tool> {
        ALL.iter().map(|(tool, _)| tool()).collect()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        let known = self.known.lock().ok().and_then(|known| known.clone());
        let known = known.ok_or("No project is open.")?;
        let (_, ask) = ALL
            .iter()
            .find(|(tool, _)| tool().name == name)
            .ok_or_else(|| format!("There is no tool called {name}."))?;
        let step = Step::begun(name, given);
        (self.tell)(step.clone());
        let answer = ask(&known, given);
        let figure = answer.as_ref().map(|answer| answer.figure.clone());
        (self.tell)(step.ended(figure.ok()));
        answer.map(|answer| shortened(answer.text))
    }
}

/// Cut at the end of a line, with what to do about it.
fn shortened(mut text: String) -> String {
    if text.len() <= MOST {
        return text;
    }
    let end = (0..=MOST).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    text.truncate(text[..end].rfind('\n').unwrap_or(end));
    text + "\nCut short here. Ask for less at a time to see the rest."
}
