//! Why Antigravity gave no answer.

use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::agent::Failure;

/// What it begins its own words with when an answer ended in an error. It says them as if they were the answer.
const FAILED: &str = "⚠ agent executor error:";

/// What the error of a request comes to.
pub(super) fn read(error: &Value) -> Failure {
    let words = error["message"].as_str().unwrap_or_default();
    match error["code"].as_i64() {
        Some(-32000) => Failure::SignedOut,
        _ => in_words(words),
    }
}

/// What it said in place of an answer, if that is what these words are.
pub(super) fn said(words: &str) -> Option<Failure> {
    Some(in_words(words.trim_start().strip_prefix(FAILED)?.trim()))
}

/// The limit of the account has been reached, as its result says without a word on when that ends.
pub(super) fn limit() -> Failure {
    Failure::Limit { ends: None }
}

fn in_words(words: &str) -> Failure {
    let has = |all: &[&str]| all.iter().any(|one| words.contains(one));
    if has(&["QUOTA_EXHAUSTED", "RESOURCE_EXHAUSTED"]) {
        let left = ["quotaResetDelay", "Resets in"]
            .iter()
            .find_map(|name| after(words, name));
        let ends = left.and_then(|left| SystemTime::now().checked_add(left));
        return Failure::Limit { ends };
    }
    if has(&["UNAVAILABLE", "INTERNAL", "overloaded"]) {
        return Failure::Busy;
    }
    if has(&[
        "network issue",
        "no such host",
        "connection refused",
        "network is unreachable",
        "i/o timeout",
    ]) {
        return Failure::Offline;
    }
    // The first line says what it is, and the rest how it went on.
    Failure::Other(words.lines().next().unwrap_or_default().to_owned())
}

/// The time that stands behind a name: "quotaResetDelay:1h2m3.5s".
fn after(words: &str, name: &str) -> Option<Duration> {
    let rest = words.split_once(name)?.1;
    let rest = rest.trim_start_matches(|c: char| c == ':' || c == '"' || c.is_whitespace());
    let mut seconds = 0.;
    let mut number = String::new();
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' | '.' => {
                number.push(c);
                continue;
            }
            'h' => 3600.,
            'm' => 60.,
            's' => 1.,
            _ => break,
        };
        let Ok(count) = std::mem::take(&mut number).parse::<f64>() else {
            break;
        };
        seconds += count * unit;
    }
    Duration::try_from_secs_f64(seconds).ok().filter(|left| !left.is_zero())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_limit_says_when_it_ends() {
        let ends = |words: &str| match said(&format!("\n{FAILED} {words}")) {
            Some(Failure::Limit { ends }) => ends.map(|ends| ends.duration_since(SystemTime::now()).unwrap().as_secs()),
            other => panic!("{other:?}"),
        };
        let near = |found: Option<u64>, seconds: u64| found.is_some_and(|found| found.abs_diff(seconds) <= 1);
        assert!(near(
            ends("429: Details: [map[quotaResetDelay:1h2m3.5s reason:QUOTA_EXHAUSTED]]"),
            3723
        ));
        assert!(near(
            ends(r#"{"reason": "QUOTA_EXHAUSTED", "quotaResetDelay": "45s"}"#),
            45
        ));
        assert!(near(ends("RESOURCE_EXHAUSTED (code 429): Resets in 4m42s."), 282));
        assert_eq!(ends("RESOURCE_EXHAUSTED"), None);
    }

    #[test]
    fn only_its_own_words_are_taken_for_a_failure() {
        assert_eq!(said("The report has the words agent executor error:"), None);
        let filter = said("\n⚠ agent executor error: generating: blocked by content safety filters\nOutput retries");
        assert_eq!(
            filter,
            Some(Failure::Other(
                "generating: blocked by content safety filters".to_owned()
            ))
        );
        assert_eq!(
            said("⚠ agent executor error: There was a network issue"),
            Some(Failure::Offline)
        );
        let error = |code: i64, message: &str| read(&json!({ "code": code, "message": message }));
        assert_eq!(error(-32000, "Authentication required"), Failure::SignedOut);
        assert_eq!(error(-32603, "Oh no"), Failure::Other("Oh no".to_owned()));
    }
}
