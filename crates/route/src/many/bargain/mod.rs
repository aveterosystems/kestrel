//! All nets together, until none is in the way of another.
//!
//! - `ahead`: the supplies before all others, which then stay
//! - `rounds`: laid again and again, while places that several want get dearer
//! - `batches`: several nets looked for at once
//! - `settle`: what still meets is taken out and joined again, then all is made shorter
//! - `swap`: nets that go round others change places with them
//! - `gather`: tracks that go the same way laid side by side
//! - `tries`: goes with different prices, and the best of them
//! - `known`: what a go starts from

pub(in crate::many) mod ahead;
pub(in crate::many) mod batches;
pub(in crate::many) mod gather;
pub(in crate::many) mod known;
pub(in crate::many) mod rounds;
pub(in crate::many) mod settle;
pub(in crate::many) mod swap;
pub(in crate::many) mod tries;
