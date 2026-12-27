//! The assistant: answers questions about the open design, on the user's own Claude Code. It can only read the design,
//! through tools that ask the same engines as the rest of the window.
//!
//! - `account`: whether Claude Code is installed and signed in, and signing in
//! - `asking`: sending a question with what is selected, stopping, and starting again; `instructions`: who the agent is
//!   and how it answers
//! - `hearing`: what comes back
//! - `conversation`: what is said, looked up and answered, as a list of items, and how it is drawn
//! - `privacy`: switching the assistant off, and keeping one project from it
//! - `panel`: the Assistant panel; `start_page`: before the first question; `ask_box`: where questions are typed
//! - `tools`: what it can ask of the design
//! - `trial`: asking real questions and holding the figures of the answers against what the tools said, by hand

mod account;
mod ask_box;
mod asking;
mod conversation;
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
use tools::Known;

/// The conversation about the open design.
#[derive(Default)]
pub(crate) struct Assistant {
    account: Account,
    talk: Talk,
    /// Claude Code while it runs, from the first question on, and what listens to it.
    agent: Option<(Agent, Task<()>)>,
    /// Looks after the time while there is work.
    clock: Option<Task<()>>,
    /// What its tools read: the design as it was at the last question.
    known: Arc<Mutex<Option<Arc<Known>>>>,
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
