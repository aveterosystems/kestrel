//! Bringing a board up to date with its schematic.
//!
//! [`ecad_check::parity::compare`] finds what differs. [`Proposal::list`] makes that a list to accept or refuse one
//! by one, and says what cannot be done and why. [`plan`] turns the accepted ones into one
//! [`Update`](ecad_edit::Update), which is one step to undo.
//!
//! [`back`] goes the other way, and brings the schematic up to date with the board.
//!
//! In reading order: `proposal` and its `sentences`, `obstacle`, `plan` with `part` for each part it changes, `nets`,
//! `copper` for the tracks that follow their pads, and `packing` for where new parts go.

pub mod back;
mod copper;
mod nets;
mod obstacle;
mod packing;
mod part;
mod plan;
mod proposal;
mod sentences;

pub use plan::plan;
pub use proposal::{Kind, Proposal, new_footprints};
