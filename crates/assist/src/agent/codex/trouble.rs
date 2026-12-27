//! Why Codex gave no answer.

use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::agent::{Failure, Phase};

/// What is known of the limits of the account, as it tells of them apart from the failure.
#[derive(Default)]
pub(super) struct Trouble {
    limit_ends: Option<SystemTime>,
}

impl Trouble {
    /// Takes note of when a limit ends that has been reached. The one that ends last counts.
    pub fn limits(&mut self, limits: &Value) {
        let windows = [&limits["primary"], &limits["secondary"]].into_iter();
        let ends = windows
            .filter(|window| window["usedPercent"].as_u64() >= Some(100))
            .filter_map(|window| window["resetsAt"].as_u64())
            .filter_map(|ends| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(ends)));
        self.limit_ends = ends.max();
    }

    /// What an error comes to.
    pub fn read(&self, error: &Value) -> Failure {
        let (kind, status) = kind(&error["codexErrorInfo"]);
        match kind {
            "usageLimitExceeded"
            | "apiKeySpendLimitExceeded"
            | "projectSpendLimitExceeded"
            | "organizationSpendLimitExceeded"
            | "gatewaySpendLimitExceeded" => Failure::Limit { ends: self.limit_ends },
            "rateLimitExceeded" | "serverOverloaded" | "internalServerError" | "policyCapacityUnavailable" => {
                Failure::Busy
            }
            "unauthorized" => Failure::SignedOut,
            "modelNotFound" => Failure::NoModel,
            _ if is_way_there(kind) => match status {
                None => Failure::Offline,
                Some(401) => Failure::SignedOut,
                Some(429 | 500..) => Failure::Busy,
                Some(_) => other(error),
            },
            _ => other(error),
        }
    }
}

/// What it is waiting for while it tries again.
pub(super) fn phase(error: &Value) -> Phase {
    match kind(&error["codexErrorInfo"]) {
        (kind, None) if is_way_there(kind) => Phase::Offline,
        _ => Phase::Busy,
    }
}

/// Its name for what happened, and what the server answered, if one did.
fn kind(info: &Value) -> (&str, Option<u64>) {
    let named = info.as_object().and_then(|info| info.iter().next());
    match named {
        Some((name, more)) => (name, more["httpStatusCode"].as_u64()),
        None => (info.as_str().unwrap_or_default(), None),
    }
}

/// Whether it is about reaching the model at all.
fn is_way_there(kind: &str) -> bool {
    let all = [
        "httpConnectionFailed",
        "responseStreamConnectionFailed",
        "responseStreamDisconnected",
        "responseTooManyFailedAttempts",
    ];
    all.contains(&kind)
}

fn other(error: &Value) -> Failure {
    Failure::Other(error["message"].as_str().unwrap_or_default().to_owned())
}
