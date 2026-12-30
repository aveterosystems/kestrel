//! How a layout is looked for, whatever it is of: a circuit, the floor plan or all parts.
//!
//! - `anneal`: makes a layout better on the exact measures, one part or two at a time
//! - `dice`: numbers that look random and are the same on every run
//! - `global`: a first idea of where everything goes, all parts at once

pub(crate) mod anneal;
pub(crate) mod dice;
pub(crate) mod global;
