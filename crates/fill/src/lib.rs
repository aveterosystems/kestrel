//! Fills copper areas.
//!
//! [`fill`] pours every area of a board and [`refill`] only those that an edit has touched. Both
//! work on a snapshot of the board and may run on any thread. The design rules come from the
//! caller, as a [`Job`].
//!
//! - `settings`: how each area is poured and how each pad joins it
//! - `job`: what to fill, and by which rules
//! - `control`: stopping early and following the work
//! - `items`: what copper keeps away from
//! - `edge`: the board's own shape
//! - `areas`: which area goes first, and how far each may reach
//! - `pour`: one area on one layer
//! - `filling`: all of them, and what is left after islands are removed
//! - `outline`: the closed lines round lines, arcs, circles and boxes
//! - `region`: joining, cutting, growing and shrinking copper

mod areas;
mod control;
mod edge;
mod filling;
mod items;
mod job;
mod outline;
mod pour;
mod region;
mod settings;

pub use control::Control;
pub use filling::{Changed, Filled, fill, refill};
pub use items::{Item, Strokes};
pub use job::{Ask, Job, Part};
pub use settings::{AreaId, Corners, Hatch, Islands, PadId, PadJoining, Pour, Settings, Smoothing, Style};
