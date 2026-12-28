//! Why there is no answer.

use std::time::SystemTime;

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The program isn't installed.
    Missing,
    /// The program doesn't know what it was started with.
    TooOld,
    SignedOut,
    /// As much as the account allows for now has been used.
    Limit {
        /// When that is over, if it was said.
        ends: Option<SystemTime>,
    },
    /// It doesn't have the conversation any more that it should go on with.
    Forgotten,
    /// The model that was chosen isn't there for this account.
    NoModel,
    /// The model couldn't be reached.
    Offline,
    /// The model has too much to do.
    Busy,
    /// It began to use this tool, which it has of its own, though it was started without any. So it was closed.
    OwnTool(String),
    /// The program ended in the middle of it. With what it said last.
    Ended(String),
    /// Anything else, in the program's own words.
    Other(String),
}

impl Failure {
    /// The program is gone, and `said` is what it said last.
    pub(super) fn ended(said: String) -> Self {
        let is_old = ["unknown option", "unexpected argument", "unrecognized subcommand"];
        match is_old.iter().any(|words| said.contains(words)) {
            true => Self::TooOld,
            false => Self::Ended(said),
        }
    }
}
