//! What a conversation has taken of each model, as the program counts it itself.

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
