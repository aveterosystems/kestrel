//! The assistant's own side of the work: running the agent that the user has installed and signed in to, and giving it
//! the tools of this program. It knows nothing about boards; whoever starts an agent says what its tools do.
//!
//! - `tool`: what a tool is called, what it is for, what it takes, how a use of it reads, and what it gives
//! - `account`: whether Claude Code is installed, new enough and signed in
//! - `agent`: a conversation with Claude Code, which runs as a program of its own

mod account;
mod agent;
mod tool;

pub use account::{Standing, forget, look, sign_in, update};
pub use agent::{Agent, Choice, Event, Failure, Model, Phase, Session, Spent, Start, models, new_id};
pub use tool::{Answer, StepWords, Tool, Tools};
