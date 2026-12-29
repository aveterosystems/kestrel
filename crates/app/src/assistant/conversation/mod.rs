//! The conversation: one list of typed items, each with a state. Everything that is said, looked up or goes wrong is an
//! item, and the panel draws nothing else.
//!
//! - `turns`: what happens to the list as questions are asked and the program answers
//! - `rows`: what is drawn of it, as a function of the list alone; `work`: the same for the work on one message
//! - `preparing`: what it writes down for a tool
//! - `questions`: what the assistant asks the user; `plan`: what it means to do, stage by stage; `consulting`: what
//!   happens to the two; `plan_card`: drawing the plan
//! - `paced`: text that is shown a paragraph at a time; `words`: its paragraphs, points and names
//! - `view`: drawing the rows; `work_view`: the work and how it folds; `step_view`: a step or a thought that opens;
//!   `step_icon`: the icon of a tool; `thought`: what is shown of a thought that isn't opened
//! - `answer`: the text of an answer; `answerer`: who gave it; `failure`: why there is none, and what helps
//! - `following`: where the conversation is scrolled to

mod answer;
mod answerer;
mod consulting;
mod failure;
mod following;
mod paced;
mod plan;
mod plan_card;
mod preparing;
mod questions;
mod rows;
mod step_icon;
mod step_view;
#[cfg(test)]
mod tests;
mod thought;
mod turns;
mod view;
mod words;
mod work;
mod work_view;

use std::time::{Duration, Instant};

use ecad_assist::{Failure, Kind, Phase};
use serde::{Deserialize, Serialize};

use super::tools::{Exchange, Step};
pub(super) use answerer::{Answerer, effort_name, logo};
pub(super) use failure::in_words;
pub(super) use following::Following;
pub(super) use paced::Paced;
pub(super) use plan::{Plan, Stage, Stands};
pub(super) use questions::{Choice, Question, Questions, Reply};

/// How something in the conversation stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    /// Not read yet by the one it was said to.
    Waiting,
    Running,
    Done,
    Failed,
    /// The user wanted no more of it.
    Stopped,
}

pub(super) struct Item {
    /// Tells it from the others for as long as the conversation lasts.
    pub id: u64,
    pub state: State,
    pub what: What,
}

pub(super) enum What {
    Message(Message),
    Answer(Paced),
    /// What the model thought, in its own summary.
    Thought(Paced),
    /// Something it looked up or worked out.
    Step(Step),
    /// A step in a conversation that was kept.
    PastStep(PastStep),
    /// What it asks the user. It runs until they are answered.
    Questions(Questions),
    /// It stands with the message that is worked on, until it is over.
    Plan(Plan),
    /// Something the user should know, in words of ours.
    Notice(String),
    /// Why there is no answer from this agent.
    Failure(Kind, Failure),
    /// The same in a conversation that was kept, when nothing can be done about it any more.
    PastFailure(String),
}

/// What is left of a step once the conversation has been put away.
pub(super) struct PastStep {
    pub words: String,
    pub figure: String,
    pub exchange: Exchange,
}

/// What the user said. Its state is that of the work on it, which are the items after it.
pub(super) struct Message {
    pub words: String,
    /// What was selected with it.
    pub about: Option<String>,
    /// The id it was sent under.
    pub sent: String,
    /// When the work on it began. `None` before that.
    pub began: Option<Instant>,
    /// How long that took, once it is over.
    pub took: Option<Duration>,
    /// It was read in the middle of the work on the message before.
    pub is_steer: bool,
    /// Who works on it. `None` in one that was kept before that was.
    pub by: Option<Answerer>,
}

/// The work that is under way.
pub(super) struct Run {
    pub phase: Phase,
    /// What it writes down for the next tool.
    preparing: Option<preparing::Preparing>,
    /// When the user asked for it to stop.
    pub stopping: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Talk {
    pub items: Vec<Item>,
    /// Who answers what is said next.
    pub asked: Answerer,
    pub run: Option<Run>,
    /// Since when it waits for the user, which is no work.
    waits: Option<Instant>,
    /// A tool waits for a datasheet that only the user can get it.
    wants_document: bool,
    /// Goes up with each item, and when one of them has changed that stays.
    count: u64,
}
