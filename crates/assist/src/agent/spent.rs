//! What a conversation has taken of each model, as the program counts it itself.

use serde_json::Value;

/// What the conversation has taken of one model since the program started.
#[derive(Clone, Debug, PartialEq)]
pub struct Spent {
    pub model: String,
    /// Tokens that were read anew.
    pub input: u64,
    /// Tokens that were written, thinking included.
    pub output: u64,
    /// Tokens that were read from the cache.
    pub cache_read: u64,
    /// Tokens that were put into the cache.
    pub cache_write: u64,
    /// At the list price. Nobody is charged this on a subscription.
    pub dollars: f64,
}

/// From the line that ends an answer. It counts from the start of the program, not of the answer. Older versions don't
/// say it.
pub(super) fn read(line: &Value) -> Vec<Spent> {
    let models = line["modelUsage"].as_object().into_iter().flatten();
    models
        .map(|(model, taken)| {
            let tokens = |key: &str| taken[key].as_u64().unwrap_or_default();
            Spent {
                model: model.clone(),
                input: tokens("inputTokens"),
                output: tokens("outputTokens"),
                cache_read: tokens("cacheReadInputTokens"),
                cache_write: tokens("cacheCreationInputTokens"),
                dollars: taken["costUSD"].as_f64().unwrap_or_default(),
            }
        })
        .collect()
}
