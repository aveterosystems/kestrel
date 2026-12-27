//! Why there is no answer. The program says it in several lines, so what they come to is gathered here.

use std::time::{Duration, SystemTime};

use serde_json::Value;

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
    /// The program ended in the middle of it. With what it said last.
    Ended(String),
    /// Anything else, in the program's own words.
    Other(String),
}

/// What has been said so far of an answer that failed.
#[derive(Default)]
pub(super) struct Trouble {
    kind: String,
    limit_ends: Option<SystemTime>,
}

impl Trouble {
    /// Takes note of what a line says about it.
    pub fn read(&mut self, line: &Value) {
        if let Some(kind) = line["error"].as_str().filter(|_| line["type"] == "assistant") {
            self.kind = kind.to_owned();
        }
        let limit = &line["rate_limit_info"];
        if limit["status"] == "rejected" {
            let ends = limit["resetsAt"].as_u64().map(Duration::from_secs);
            self.limit_ends = ends.and_then(|ends| SystemTime::UNIX_EPOCH.checked_add(ends));
        }
    }

    /// What it was, by the line that ends the answer. What was noted is used up.
    pub fn end(&mut self, line: &Value) -> Failure {
        let Self { kind, limit_ends } = std::mem::take(self);
        let status = &line["api_error_status"];
        match kind.as_str() {
            "authentication_failed" => Failure::SignedOut,
            "rate_limit" => Failure::Limit { ends: limit_ends },
            // Without a status there was no answer at all, so it never got there.
            "server_error" if status.is_null() => Failure::Offline,
            "server_error" | "overloaded" => Failure::Busy,
            "model_not_found" => Failure::NoModel,
            _ if line["startup_failure_reason"] == "resume_target_not_found" => Failure::Forgotten,
            _ => match words(line) {
                // Older versions give it no name.
                words if words.starts_with("No conversation found") => Failure::Forgotten,
                words => Failure::Other(words),
            },
        }
    }
}

impl Failure {
    /// The program is gone, and `said` is what it said last.
    pub(super) fn ended(said: String) -> Self {
        match said.contains("unknown option") {
            true => Self::TooOld,
            false => Self::Ended(said),
        }
    }
}

fn words(line: &Value) -> String {
    let listed = line["errors"].as_array().and_then(|all| all.first());
    let why = line["result"].as_str().or(listed.and_then(Value::as_str));
    why.unwrap_or_default().trim_start_matches("API Error: ").to_owned()
}
