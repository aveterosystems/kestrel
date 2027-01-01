//! Power and heat on the real copper of a board.
//!
//! A [`Setup`] says what the board's files cannot: what feeds it, what draws from it and how it is
//! cooled. A [`Solver`] answers with [`Results`], and [`Background`] does so away from the interface
//! thread.
//!
//! In reading order:
//!
//! - `setup` is the user's side of a question, and `problem` what may be wrong with it.
//! - `stack`, `copper`, `holes` and `outline` read the board.
//! - `mesh` lays squares over the copper, and `equations` solves large sets of equations.
//! - `power` finds the currents and `heat` the temperatures, painted as a `map`.
//! - [`impedance`] works out what signals meet along a track, apart from all this.
//! - [`ibis`] reads what chip makers say of their drivers and receivers.
//! - [`signals`] looks for what harms signals on their way.
//! - [`loops`] works out the inductance of the loop that a converter switches its current in.
//! - [`decoupling`] works out the impedance a load sees into its supply, and what each capacitor does for it.
//! - [`emissions`] estimates what the board radiates, against the limits a product is tested to.
//! - `session` ties them together, watched through a `control`.
//! - `sets` is a small tool for finding what belongs together.

mod control;
mod copper;
pub mod decoupling;
pub mod emissions;
mod equations;
mod heat;
mod holes;
pub mod ibis;
pub mod impedance;
pub mod loops;
mod map;
mod mesh;
mod outline;
mod power;
mod problem;
mod session;
mod sets;
mod setup;
pub mod signals;
#[cfg(test)]
#[path = "../tests/small_boards/mod.rs"]
mod small_boards;
mod stack;

// The shared test boards name this crate from outside.
#[cfg(test)]
extern crate self as ecad_sim;

pub use control::Control;
pub use heat::{CableResult, Heat, HotPlace, NoSink, PartResult, ReadingResult, SinkHeat, SinkResult};
pub use map::{Map, MapSquare};
pub use power::{HoleResult, LayerLoss, LoadResult, Place, Power, SourceResult, Spot};
pub use problem::{Failure, Problem};
pub use session::{Aim, Background, News, Resistance, Results, Solver, Study};
pub use setup::*;
pub use stack::{OuterLayer, odd_hole, outer_copper};
