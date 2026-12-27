//! What the assistant can ask of the open design, and do to a draft of it. What these say comes from the same engines as
//! the panels and tables, and what they do is the list of actions that the window has as well. None changes the design.
//!
//! - `known`: the design as it was when the question was asked, with what is already worked out of it
//! - `given`: reading what a tool was given; `writing`: names, figures and lists in an answer
//! - `overview`, `find`: what there is
//! - `parts`, `nets`, `distances`, `board_setup`: what is known of it
//! - `layout_needs`: what the circuit needs of its layout, and whether the board gives it
//! - `checks`: asking for the checks
//! - `simulate`: asking the solver; `loads`: what with, `results`: its answers in words
//! - `find_parts`, `symbols`: the parts there are in the libraries, to build with; `datasheets`: what documents say of
//!   them
//! - `workbench`: the draft, with every action of `ecad_actions` as a tool
//! - `steps`: one use of a tool, as the panel shows it

mod board_setup;
mod checks;
mod datasheets;
mod distances;
mod find;
mod find_parts;
mod given;
mod known;
mod layout_needs;
mod loads;
mod nets;
mod overview;
mod parts;
mod results;
mod simulate;
mod steps;
mod symbols;
#[cfg(test)]
mod tests;
mod workbench;
mod writing;

use std::sync::{Arc, Mutex, PoisonError};

use ecad_assist::{Tool, Tools};
use serde_json::Value;

use super::conversation::State;
pub(super) use known::Known;
pub(super) use steps::Step;
pub(super) use workbench::Workbench;

/// The most letters an answer has. More would fill what the agent can keep in mind.
const MOST: usize = 24_000;

/// What a tool says, and the one figure of it that is worth showing in the panel. That is empty if there is none.
#[derive(Default)]
struct Answer {
    text: String,
    figure: String,
    /// As PNG, for the agent to look at.
    pictures: Vec<Vec<u8>>,
}

impl Answer {
    fn new(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

type Asking = fn(&Known, &Value) -> Result<Answer, String>;

/// Every tool that only reads, with who answers it.
const ALL: [(fn() -> Tool, Asking); 12] = [
    (overview::tool, overview::answer),
    (find::tool, find::answer),
    (parts::tool, parts::answer),
    (nets::tool, nets::answer),
    (distances::tool, distances::answer),
    (layout_needs::tool, layout_needs::answer),
    (board_setup::tool, board_setup::answer),
    (checks::tool, checks::answer),
    (simulate::tool, simulate::answer),
    (find_parts::tool, find_parts::answer),
    (symbols::tool, symbols::answer),
    (datasheets::tool, datasheets::answer),
];

/// One tool by its name.
#[cfg(test)]
pub(super) fn tool(name: &str) -> Tool {
    let mut all = ALL.iter().map(|(tool, _)| tool());
    all.find(|tool| tool.name == name).unwrap()
}

/// Answers the agent from the design as it was at the last question, or from its own draft of it.
pub(super) struct Reader {
    pub known: Arc<Mutex<Option<Arc<Known>>>>,
    pub bench: Arc<Mutex<Workbench>>,
    /// Told when a tool is used, and again when it is done or has failed.
    pub tell: Box<dyn Fn(Step, State) + Send + Sync>,
}

impl Tools for Reader {
    fn list(&self) -> Vec<Tool> {
        let reading = ALL.iter().map(|(tool, _)| tool());
        let changing = ecad_actions::ALL.iter().map(workbench::tool);
        reading
            .chain(changing)
            .chain(workbench::TOOLS.map(|tool| tool()))
            .collect()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<ecad_assist::Answer, String> {
        let known = self.known.lock().ok().and_then(|known| known.clone());
        let known = known.ok_or("No project is open.")?;
        let tool = self.list().into_iter().find(|tool| tool.name == name);
        let tool = tool.ok_or_else(|| no_tool(name))?;
        let mut step = Step::begun(&tool, given);
        (self.tell)(step.clone(), State::Running);
        let answer = self.ask(name, given, &known);
        if let Ok(answer) = &answer {
            step.figure.clone_from(&answer.figure);
        }
        (self.tell)(step, if answer.is_ok() { State::Done } else { State::Failed });
        answer.map(|answer| ecad_assist::Answer {
            // This one says itself which pages it left out.
            text: match name == datasheets::NAME {
                true => answer.text,
                false => shortened(answer.text),
            },
            pictures: answer.pictures,
        })
    }
}

impl Reader {
    fn ask(&self, name: &str, given: &Value, asked: &Arc<Known>) -> Result<Answer, String> {
        // One that failed has left no half of a draft.
        let mut bench = self.bench.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kind) = ecad_actions::find(name) {
            return bench.take(kind, given, asked);
        }
        if let Some(answer) = bench.use_tool(name) {
            return answer;
        }
        let known = bench.reading(asked)?;
        drop(bench);
        let (_, ask) = ALL
            .iter()
            .find(|(tool, _)| tool().name == name)
            .ok_or_else(|| no_tool(name))?;
        ask(&known, given)
    }
}

fn no_tool(name: &str) -> String {
    format!("There is no tool called {name}.")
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
