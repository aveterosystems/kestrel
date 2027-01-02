//! What a circuit needs of its layout, read from its schematic and its board, each need with its reason.
//!
//! [`find`] reads the needs from a design. [`merge`] puts what documents and the user say above that, and [`judge`]
//! says how well a placed board meets them. In reading order:
//!
//! - `need`: what a need is, and what it asks for
//! - `rules_used`: the published rules the finders go by
//! - `circuit`: the parts and nets of a design as the finders read them
//! - `rails`: which nets carry supply, and what feeds and loads them
//! - `power_path`: the nets that their current runs through
//! - `find`: the finders, one for each sort of need
//! - `corrections`: what documents and the user say, and how that wins over what was found
//! - `file`: corrections as the project's own file has them
//! - `judge`: how well a board meets its needs
//! - `loops`: the loops of converters, for the simulation of their inductance; `signal_loop`: the loop of a signal, for
//!   its emissions
//! - `decoupling`: the capacitors of each load, for the simulation of its supply's impedance
//! - `markings`: what the silkscreen has to say of the circuit

mod circuit;
mod corrections;
mod decoupling;
mod file;
mod find;
mod judge;
mod loops;
mod markings;
mod modules;
mod need;
mod power_path;
mod rails;
mod rules_used;
mod signal_loop;

pub use circuit::Circuit;
pub use corrections::{Corrections, merge};
pub use decoupling::{Decoupling, Figures, Given, USUAL_ESR, decoupling};
pub use find::{Findings, Hot, Supply, find};
pub use judge::{Judgement, Measured, judge};
pub use loops::switching_loops;
pub use markings::{Identity, Marking, MarkingAbout, MarkingKind, Markings, markings};
pub use need::{Ask, Document, Key, Kind, Need, Origin, PinName, Rule, Spot, Sure, part_id, part_with};
pub use rails::{Rail, is_connector};
pub use signal_loop::signal_loop;
