//! What it says of the tokens a conversation has taken.

use serde_json::Value;

use crate::agent::Spent;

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
