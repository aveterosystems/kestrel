//! The assistant's own side of the work: running the agent that the user has installed and signed in to, and giving it
//! the tools of this program. It knows nothing about boards; whoever starts an agent says what its tools do.
//!
//! - `tool`: what a tool is called, what it is for, what it takes, and how a use of it reads
//! - `agent`: a conversation with Claude Code, which runs as a program of its own

mod agent;
mod tool;

pub use agent::{Agent, Event, Phase, Start, find, is_signed_in, new_id, sign_in};
pub use tool::{StepWords, Tool, Tools};
