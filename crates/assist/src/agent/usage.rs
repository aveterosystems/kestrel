//! The tokens and the cost of a conversation, as Claude Code counts them.

use serde_json::Value;

/// What one model has used in the conversation so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub model: String,
    /// Tokens that were neither read from the cache nor written to it.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// At the list prices of the API, whatever the user's plan is.
    pub dollars: f64,
}

/// What the line that ends an answer says of it. Any other line has nothing.
pub(super) fn read(line: &str) -> Option<Vec<Usage>> {
    // Most lines are pieces of words, so they aren't read a second time.
    if !line.contains("\"modelUsage\"") {
        return None;
    }
    let line: Value = serde_json::from_str(line).ok()?;
    if line["type"] != "result" {
        return None;
    }
    let of_model = |(model, used): (&String, &Value)| {
        let tokens = |name: &str| used[name].as_u64().unwrap_or_default();
        Usage {
            model: model.clone(),
            input: tokens("inputTokens"),
            output: tokens("outputTokens"),
            cache_read: tokens("cacheReadInputTokens"),
            cache_write: tokens("cacheCreationInputTokens"),
            dollars: used["costUSD"].as_f64().unwrap_or_default(),
        }
    };
    Some(line["modelUsage"].as_object()?.iter().map(of_model).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_an_answer_says_what_each_model_used() {
        let end = r#"{"type":"result","is_error":true,"modelUsage":{"claude-a":{"inputTokens":3,"outputTokens":40,
            "cacheReadInputTokens":500,"cacheCreationInputTokens":60,"costUSD":0.25},"claude-b":{"outputTokens":7}}}"#;
        let first = Usage {
            model: "claude-a".to_owned(),
            input: 3,
            output: 40,
            cache_read: 500,
            cache_write: 60,
            dollars: 0.25,
        };
        let second = Usage {
            model: "claude-b".to_owned(),
            output: 7,
            ..Usage::default()
        };
        assert_eq!(read(end), Some(vec![first, second]));
        // The same words in something that was said.
        assert_eq!(
            read(r#"{"type":"assistant","message":"\"modelUsage\"","modelUsage":{}}"#),
            None
        );
        assert_eq!(read(r#"{"type":"result","is_error":false}"#), None);
    }
}
