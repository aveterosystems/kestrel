//! What the design rules ask for between two things on a board, and why.
//!
//! - [`item`]: the things rules are asked about
//! - [`shape`]: their exact outlines, and how far they are apart
//! - `constraint`: the kinds of things a rule can ask for
//! - `expression`: the language of conditions
//! - `facts`: what rules need to know about a board
//! - `custom`: the project's own rule file
//! - `engine`: puts it all together in [`Rules`]
//! - `net`: what single nets ask for: reading it, changing it, and what counts for them
//! - `vias`: how their holes are closed, vias in pads, how deep they may be, and stacked microvias
//! - `change`: what is different between two boards, for whoever asks again only near an edit

mod change;
mod constraint;
mod custom;
mod engine;
mod expression;
mod facts;
pub mod item;
mod net;
#[cfg(test)]
mod sample;
pub mod shape;
mod vias;

pub use change::Change;
pub use constraint::Constraint;
pub use custom::Problem;
pub use engine::{Answer, ClassPart, Reason, Rules};
pub use facts::{BoardEdge, Courtyards, EdgeFault, Pair, limits_in_force, pairs, usual_class};
pub use item::{Item, ItemId};
pub use net::{InForce, NetChange, NetRange, NetRules, Origin, rename_nets};
pub use vias::{AspectRatio, IPC_4761, InPad, Ipc4761, cover_of, is_filled_and_capped, is_under_part};
