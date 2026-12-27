//! The assistant: answers questions about the open design and works on a draft of it, on the user's own Claude Code. Its
//! tools ask the same engines as the rest of the window. What it changed in the draft is handed to `crate::proposals`.
//!
//! - `account`: whether Claude Code is installed, new enough and signed in, and mending it
//! - `asking`: sending a question with what is selected, stopping, and starting again; `instructions`: who the agent is
//!   and how it answers
//! - `hearing`: what comes back
//! - `drafting`: handing its draft over for the user to decide on, and what comes of that
//! - `conversation`: what is said, looked up and answered, as a list of items, and how it is drawn
//! - `privacy`: switching the assistant off, and keeping one project from it
//! - `panel`: the Assistant panel; `start_page`: before the first question; `ask_box`: where questions are typed
//! - `tools`: what it can ask of the design, and do to its draft
//! - `dates`: points in time in words
//! - `trial`: asking real questions and holding the figures of the answers against what the tools said, by hand

mod account;
mod ask_box;
mod asking;
mod conversation;
mod dates;
mod drafting;
mod hearing;
mod instructions;
mod panel;
mod privacy;
mod start_page;
#[cfg(test)]
mod tests;
mod tools;
#[cfg(test)]
mod trial;

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use ecad_assist::Agent;
use gpui::Task;

use crate::{design::Design, workspace::Selection};
use account::Account;
use conversation::{Following, Talk};
use tools::{Known, Workbench};

/// The conversation about the open design.
#[derive(Default)]
pub(crate) struct Assistant {
    account: Account,
    /// Why signing in or updating didn't work the last time.
    not_mended: Option<String>,
    talk: Talk,
    /// Claude Code while it runs, from the first question on, and what listens to it.
    agent: Option<(Agent, Task<()>)>,
    /// Looks after the time while there is work.
    clock: Option<Task<()>>,
    /// What its tools read: the design as it was at the last question.
    known: Arc<Mutex<Option<Arc<Known>>>>,
    /// The draft it works on.
    bench: Arc<Mutex<Workbench>>,
    /// What became of the last draft, in words for the agent, until it has been told.
    decided: Option<&'static str>,
    /// The draft is being made again on a board that has changed.
    redoing: Option<Task<()>>,
    /// The design the last question was about, to tell whether it has changed since.
    asked_about: Option<Arc<Design>>,
    /// The messages whose work is unfolded.
    open_work: HashSet<u64>,
    following: Following,
    /// What is selected stays out of the next question, until something else is selected.
    left_out: Option<Selection>,
    /// The user wants nothing of this project sent.
    is_private: bool,
}
