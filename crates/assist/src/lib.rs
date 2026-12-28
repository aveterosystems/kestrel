//! The assistant's own side of the work: running the agent that the user has installed and signed in to, and giving it
//! the tools of this program. It knows nothing about boards; whoever starts an agent says what its tools do.
//!
//! - `kind`: which agents there are; `home`: the folder that one of them has for its work for us
//! - `tool`: what a tool is called, what it is for, what it takes, how a use of it reads, and what it gives
//! - `account`: whether an agent is installed, new enough and signed in
//! - `agent`: a conversation with one, which runs as a program of its own
//! - `log`: what agents were told, said and did, written down to find out afterwards where one went wrong

mod account;
mod agent;
mod home;
mod kind;
mod log;
mod tool;

pub use account::{Standing, find, forget, install, look, sign_in, sign_out, update};
pub use agent::{Agent, Choice, DEFAULT, Event, Failure, Model, Phase, Session, Spent, Start, models, new_id};
pub use kind::Kind;
pub use log::Log;
pub use tool::{Answer, StepWords, Tool, Tools};
