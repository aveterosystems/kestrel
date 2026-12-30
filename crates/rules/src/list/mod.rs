//! The rules of a board as a list, for whoever shows them: which there are, what they are about, and which of them
//! holds.
//!
//! - `listed`: [`Rules::listed`], every rule from the strongest to the weakest
//! - `covers`: [`Rules::covers`], what a rule is about
//! - `order`: [`Rules::move_rule`], putting one of the project's own rules before another
//! - `between`: [`Rules::clearance_between`], what two classes or two kinds of copper keep from each other, and
//!   changing it
//! - `trail`: [`Rules::trail`], every rule about the gap between two things, and the one that holds

mod between;
mod covers;
mod listed;
mod order;
#[cfg(test)]
mod tests;
mod trail;

pub use between::{Between, CopperKind, Sides};
pub use listed::{Asked, Listed, RuleKind};
pub use trail::{Step, Trail, Unruled};
