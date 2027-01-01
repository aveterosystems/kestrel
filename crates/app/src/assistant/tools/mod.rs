//! What the assistant can ask of the open design, and do to a draft of it. What these say comes from the same engines as
//! the panels and tables, and what they do is the list of actions that the window has as well. None changes the design.
//!
//! - `known`: the design as it was when the question was asked, with what is already worked out of it
//! - `given`: reading what a tool was given; `writing`: names, figures and lists in an answer
//! - `overview`, `find`: what there is
//! - `parts`, `nets`, `distances`, `board_setup`: what is known of it
//! - `copper_table`: the board as one draws copper on it, every pad with its place
//! - `layout_needs`: what the circuit needs of its layout, and whether the board gives it
//! - `checks`: asking for the checks
//! - `simulate`: asking the solver; `results`: its answers in words, `ground`: how whole the ground is, and `loops`:
//!   the switching loops; `circuit`: ngspice on the schematic, as the Circuit part of the Simulation panel runs it
//! - `find_parts`, `symbols`: the parts there are in the libraries, to build with, `alike` for short lists of them;
//!   `datasheets`: what documents say of them, `passages`: what a maker's server says in place of one
//! - `picture`: how the board or a sheet looks, `copper_picture`: which copper is whose,
//!   and `solved_picture`: where the current is dense or the board warm
//! - `window`: questions for the user and the plan, which the window answers
//! - `workbench`: the draft, with every action of `ecad_actions` as a tool
//! - `trying`: ways to place parts, looked at in the draft and none kept
//! - `second`: having a second agent do one thing. `makers`: 3D models made by one beside the work of the first, with the
//!   tools in `few`; `reviewer`: what one that has never seen the board would mend
//! - `steps`: one use of a tool, as the panel shows it; `exchange`: what it was given and what it answered

mod alike;
mod board_setup;
mod checks;
mod circuit;
mod copper_picture;
mod copper_table;
mod datasheets;
mod decoupling;
mod distances;
mod emissions;
mod exchange;
mod few;
mod find;
mod find_parts;
mod given;
mod ground;
mod known;
mod layout_needs;
mod loops;
mod makers;
mod nets;
mod overview;
mod parts;
mod passages;
mod picture;
mod results;
mod reviewer;
mod second;
mod simulate;
mod solved_picture;
mod steps;
mod symbols;
#[cfg(test)]
mod tests;
mod trying;
mod window;
mod workbench;
mod writing;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use ecad_assist::{Tool, Tools};
use serde_json::Value;

use super::{
    conversation::{Reply, State},
    guides,
};
use crate::drawings::film::Snapshot;
pub(super) use exchange::Exchange;
pub(super) use known::Known;
pub(super) use makers::Makers;
pub(super) use steps::Step;
pub(super) use window::Request;
pub(super) use workbench::Workbench;

/// The most letters an answer has. More would fill what the agent can keep in mind.
const MOST: usize = 24_000;
/// The panel is told no oftener how far a tool is.
const PACE: Duration = Duration::from_millis(200);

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
const ALL: [(fn() -> Tool, Asking); 15] = [
    (overview::tool, overview::answer),
    (find::tool, find::answer),
    (parts::tool, parts::answer),
    (nets::tool, nets::answer),
    (copper_table::tool, copper_table::answer),
    (distances::tool, distances::answer),
    (layout_needs::tool, layout_needs::answer),
    (board_setup::tool, board_setup::answer),
    (checks::tool, checks::answer),
    (simulate::tool, simulate::answer),
    (find_parts::tool, find_parts::answer),
    (symbols::tool, symbols::answer),
    (datasheets::tool, datasheets::answer),
    (guides::tool, |_, given| guides::text(given).map(Answer::new)),
    (picture::tool, picture::answer),
];

/// One tool by its name.
#[cfg(test)]
pub(super) fn tool(name: &str) -> Tool {
    let mut all = ALL.iter().map(|(tool, _)| tool());
    all.find(|tool| tool.name == name).unwrap()
}

/// Every tool whose use is a step of the work.
#[cfg(test)]
pub(super) fn names() -> Vec<&'static str> {
    let reading = ALL.iter().map(|(tool, _)| tool().name);
    let changing = ecad_actions::ALL.iter().map(|kind| kind.name);
    let of_draft = workbench::TOOLS.map(|tool| tool().name);
    reading
        .chain(changing)
        .chain(of_draft)
        .chain([makers::NAME, reviewer::NAME])
        .collect()
}

/// Answers the agent from the design as it was at the last question, or from its own draft of it.
pub(super) struct Reader {
    pub known: Arc<Mutex<Option<Arc<Known>>>>,
    pub bench: Arc<Mutex<Workbench>>,
    /// Told when a tool is used, and again when it is done or has failed.
    pub tell: Box<dyn Fn(Step, State) + Send + Sync>,
    /// Told how the draft stands after each change to it, and `None` when it is gone.
    pub show: Box<dyn Fn(Option<Snapshot>) + Send + Sync>,
    /// Hands over what only the window can answer.
    pub hand_over: Box<dyn Fn(Request, Reply) + Send + Sync>,
    /// The user is to look at a stage first, so nothing more is done in the draft.
    pub held: Arc<AtomicBool>,
    /// Makes 3D models beside the work and reviews layouts. Without them the agent does both itself.
    pub makers: Option<Arc<Makers>>,
}

#[cfg(test)]
impl Reader {
    /// One with no window to tell or to ask.
    pub fn alone(known: Arc<Mutex<Option<Arc<Known>>>>, bench: Arc<Mutex<Workbench>>) -> Self {
        Self {
            known,
            bench,
            tell: Box::new(|_, _| ()),
            show: Box::new(|_| ()),
            hand_over: Box::new(|_, _| ()),
            held: Arc::default(),
            makers: None,
        }
    }
}

impl Tools for Reader {
    fn list(&self) -> Vec<Tool> {
        let reading = ALL.iter().map(|(tool, _)| tool());
        let makes_models_itself = |kind: &&ecad_actions::Kind| self.makers.is_none() || kind.name != makers::MODEL;
        let changing = ecad_actions::ALL
            .iter()
            .filter(makes_models_itself)
            .map(workbench::tool);
        reading
            .chain(changing)
            .chain(self.makers.iter().flat_map(|_| [makers::tool(), reviewer::tool()]))
            .chain([trying::tool()])
            .chain(workbench::TOOLS.map(|tool| tool()))
            .chain(window::TOOLS.map(|tool| tool()))
            .collect()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<ecad_assist::Answer, String> {
        let known = self.known().ok_or("No project is open.")?;
        let tool = self.list().into_iter().find(|tool| tool.name == name);
        let tool = tool.ok_or_else(|| no_tool(name))?;
        if let Some(request) = window::request(name, given) {
            return window::answered(request?, &*self.hand_over, &known).map(Into::into);
        }
        let mut step = Step::begun(&tool, given);
        (self.tell)(step.clone(), State::Running);
        let answer = match tool.changes && self.held.load(Ordering::Relaxed) {
            true => Err("The user looks at this stage before anything else is done. End your turn now.".to_owned()),
            false => self.ask(name, given, &known, &self.followed(&step)),
        };
        match &answer {
            Ok(answer) => {
                step.figure.clone_from(&answer.figure);
                step.exchange.answer(&answer.text);
            }
            Err(why) => step.exchange.answer(why),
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
    fn known(&self) -> Option<Arc<Known>> {
        self.known.lock().ok().and_then(|known| known.clone())
    }

    /// Tells the panel how far a step is.
    fn followed<'a>(&'a self, step: &'a Step) -> impl Fn(String) + Sync + 'a {
        let last = Mutex::new(None::<Instant>);
        move |so_far| {
            let Ok(mut last) = last.lock() else { return };
            if last.is_none_or(|last| last.elapsed() >= PACE) {
                *last = Some(Instant::now());
                let mut step = step.clone();
                step.figure = so_far;
                (self.tell)(step, State::Running);
            }
        }
    }

    fn ask(
        &self,
        name: &str,
        given: &Value,
        asked: &Arc<Known>,
        so_far: &(dyn Fn(String) + Sync),
    ) -> Result<Answer, String> {
        // One that failed has left no half of a draft.
        let lock = || self.bench.lock().unwrap_or_else(PoisonError::into_inner);
        match &self.makers {
            Some(makers) if name == makers::NAME => return makers.order(given, asked),
            Some(makers) if name == reviewer::NAME => {
                // The draft is free meanwhile, as the reviewer looks at it.
                let known = lock().reading(asked)?;
                return reviewer::answer(makers, given, &known);
            }
            _ => {}
        }
        let mut bench = lock();
        if name == trying::NAME {
            return bench.compare(given, asked);
        }
        let changed = match ecad_actions::find(name) {
            Some(kind) => Some(bench.take(kind, given, asked, so_far, &*self.show)),
            None => bench.use_tool(name, self.makers.is_some()),
        };
        if let Some(answer) = changed {
            // Also after one that failed, as it may have shown how far it got.
            (self.show)(bench.snapshot());
            let mut answer = answer?;
            if name == "draw_circuit" {
                answer.text += &datasheets::unread(&*bench.reading(asked)?);
            }
            return Ok(answer);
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
