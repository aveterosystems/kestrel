//! What has to be joined.
//!
//! - `task`: the nets, as pieces of copper to be joined
//! - `pieces`: which of these are one by now
//! - `passing`: nets that pass a part before they go on
//! - `islands`: ground that tracks may cut apart, routed like other nets
//! - `shut`: pads that nothing can lead to, and why

pub(in crate::many) mod islands;
pub(in crate::many) mod passing;
pub(in crate::many) mod pieces;
pub(in crate::many) mod shut;
pub(in crate::many) mod task;
