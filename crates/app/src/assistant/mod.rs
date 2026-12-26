//! The assistant: answers questions about the open design, on the user's own Claude Code. It can only read the design,
//! through tools that ask the same engines as the rest of the window.
//!
//! - `account`: whether Claude Code is installed and signed in, and signing in
//! - `asking`: sending a question with what is selected, stopping, and starting again
//! - `hearing`: what comes back
//! - `privacy`: switching the assistant off, and keeping one project from it
//! - `words`: the words of an answer, with the names in it that can be clicked
//! - `panel`: the Assistant panel; `start_page`: before the first question; `conversation`: after it; `ask_box`: where
//!   questions are typed
//! - `tools`: what it can ask of the design
//! - `trial`: asking real questions and holding the figures of the answers against what the tools said, by hand

mod account;
mod ask_box;
mod asking;
mod conversation;
mod hearing;
mod panel;
mod privacy;
mod start_page;
#[cfg(test)]
mod tests;
mod tools;
#[cfg(test)]
mod trial;
mod words;

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use ecad_assist::Agent;
use gpui::Task;

use crate::{design::Design, workspace::Selection};
use account::Account;
use tools::{Known, Step};
use words::Words;

/// The conversation about the open design.
#[derive(Default)]
pub(crate) struct Assistant {
    account: Account,
    talk: Vec<Said>,
    /// Claude Code while it runs, from the first question on, and what listens to it.
    agent: Option<(Agent, Task<()>)>,
    /// What its tools read: the design as it was at the last question.
    known: Arc<Mutex<Option<Arc<Known>>>>,
    /// The design the last question was about, to tell whether it has changed since.
    asked_about: Option<Arc<Design>>,
    is_busy: bool,
    /// Long runs of steps that are unfolded, by where in the conversation each begins.
    open_steps: HashSet<usize>,
    /// What is selected stays out of the next question, until something else is selected.
    left_out: Option<Selection>,
    /// The user wants nothing of this project sent.
    is_private: bool,
}

/// One thing in the conversation.
enum Said {
    /// A question, and what was selected with it.
    You {
        words: String,
        about: Option<String>,
    },
    Answer(Words),
    /// Something it looked up or worked out.
    Step(Step),
    /// The user wanted no more of the answer.
    Stopped,
    /// Something that went wrong, in words of ours.
    Note(String),
}
