//! Checks of a symbol by itself, as the symbol editor runs them after each change: pins on top of each other, pins
//! off the grid, pin numbers used twice, power pins of the wrong kind, and a missing reference or value.
//!
//! - `pins`: what is wrong with the pins
//! - `fields`: what is wrong with the fields

mod fields;
mod pins;
#[cfg(test)]
mod tests;

use ecad_model::{Nm, Point, SymbolDef};

/// The grid pin ends keep to, so that wires on a sheet's usual grid reach them: 50 mil.
pub const PIN_GRID: Nm = 1_270_000;

/// Something in the symbol a finding is about: a pin by the place of its unit and its place there, or a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    Pin(usize, usize),
    Field(usize),
}

/// One thing that is wrong with a symbol, in words for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub text: String,
    pub subjects: Vec<Subject>,
    pub at: Point,
}

/// Everything that is wrong with a symbol that stands at the origin.
pub fn check(symbol: &SymbolDef) -> Vec<Finding> {
    let mut found = pins::check(symbol);
    found.extend(fields::check(symbol));
    found
}
