//! The assistant: answers questions about the open design and works on a draft of it, on the user's own agent:
//! Claude Code, Codex, or Gemini through Antigravity. Its tools ask the same engines as the rest of the window. What it
//! changed in the draft is handed to `crate::proposals`.
//!
//! - `account`: whether the agent is installed, new enough and signed in, and mending it
//! - `asking`: sending a question with what is selected, stopping, and starting again; `telling`: what the agent
//!   is told with it; `instructions`: who the agent is and how it answers
//! - `hearing`: what comes back
//! - `consulting`: its questions for the user, and its plan with a stop after each stage
//! - `drafting`: handing its draft over for the user to decide on, and what comes of that
//! - `conversation`: what is said, looked up and answered, as a list of items, and how it is drawn
//! - `privacy`: switching the assistant off, and keeping one project from it
//! - `settings`: its pages in the Settings window
//! - `panel`: the Assistant panel; `start`: before the first question; `ask_box`: where questions are typed
//! - `tools`: what it can ask of the design, and do to its draft
//! - `documents`: datasheets: which one is meant, getting it, and asking the user for it
//! - `keeping`: conversations on this computer, to go on with another day; `choosing`: which agent and model answers
//! - `dates`: points in time in words
//! - `trial`: asking real questions and holding the figures of the answers against what the tools said, by hand

mod account;
mod ask_box;
mod asking;
mod choosing;
mod consulting;
mod conversation;
mod dates;
pub(crate) mod documents;
mod drafting;
mod guides;
mod hearing;
mod instructions;
mod keeping;
mod panel;
mod privacy;
mod settings;
mod start;
mod telling;
#[cfg(test)]
mod tests;
mod tools;
#[cfg(test)]
pub(crate) mod trial;
#[cfg(test)]
mod watching_tests;

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, atomic::AtomicBool},
};

use ecad_assist::{Agent, Choice, Log, Model};
use gpui::Task;

use crate::{design::Design, layout::Layout, workspace::Selection};
use account::Account;
pub(crate) use choosing::AssistantChoice;
pub(crate) use consulting::HINT;
use conversation::{Following, Talk};
use documents::Documents;
use keeping::Keeping;
use tools::{Known, Makers, Step, Workbench};

/// The agent, what listens to it, and what it was started with.
struct Running {
    /// Tells it from the one before.
    name: String,
    agent: Agent,
    _listens: Task<()>,
    choice: Choice,
    may_search: bool,
    /// Where its work is written down.
    log: Option<Log>,
    /// Those that make 3D models beside it, and end with it.
    makers: Arc<Makers>,
}

/// The conversation about the open design.
#[derive(Default)]
pub(crate) struct Assistant {
    account: Account,
    /// Why signing in or updating didn't work the last time.
    not_mended: Option<String>,
    talk: Talk,
    /// The agent while it runs, from the first question on.
    agent: Option<Running>,
    kept: Keeping,
    /// The models there are, once they were asked for.
    models: Option<Vec<Model>>,
    finding_models: Option<Task<()>>,
    /// What is in the box is asked as soon as it can be.
    asks_when_ready: bool,
    /// Looks after the time while there is work.
    clock: Option<Task<()>>,
    /// What its tools read: the design as it was at the last question.
    known: Arc<Mutex<Option<Arc<Known>>>>,
    /// The draft it works on.
    bench: Arc<Mutex<Workbench>>,
    /// The datasheets it reads.
    pub(crate) documents: Arc<Documents>,
    /// The searches of the web on their way, by the agent's id for each.
    searches: HashMap<String, Step>,
    /// How far what the tools wait for has changed, as it was drawn.
    documents_drawn: u64,
    /// A stage waits for the user, and the tools change nothing until they have said something.
    held: Arc<AtomicBool>,
    /// What the empty box to ask in says.
    hinted: &'static str,
    /// The stages of the plan that the user has folded or unfolded, by their place in it.
    open_stages: HashMap<usize, bool>,
    /// What became of the last draft, in words for the agent, until it has been told.
    decided: Option<&'static str>,
    /// The draft is offered as soon as no tool has it any more.
    offering: Option<Task<()>>,
    /// The draft is being made again on a board that has changed.
    redoing: Option<Task<()>>,
    /// The design the last question was about, to tell whether it has changed since.
    asked_about: Option<Arc<Design>>,
    /// The messages whose work is unfolded.
    open_work: HashSet<u64>,
    /// The steps and thoughts that are opened to be read in full.
    open_steps: HashSet<u64>,
    following: Following,
    /// What is selected stays out of the next question, until something else is selected.
    left_out: Option<Selection>,
    /// The start page is only looked at, and the assistant is still off. The layout without it, and that with it.
    looked_in: Option<Box<(Layout, Layout)>>,
    /// The agent has given its answer, but 3D models are still being made for its draft.
    has_answered: bool,
    /// The user wants nothing of this project sent.
    is_private: bool,
}
