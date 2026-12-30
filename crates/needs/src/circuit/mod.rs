//! The circuit as the finders read it: the parts and nets of the board, with what the schematic says of them.
//!
//! - `read`: putting it together from a board and its schematic
//! - `guess`: what the pins are for when nothing says it
//! - `sort`: what sort of part something is
//! - `pin`: what the name of a pin says
//! - `ask`: the questions the finders ask of it

mod ask;
mod guess;
mod pin;
mod read;
#[cfg(test)]
pub(crate) mod sketch;
mod sort;

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::{Board, NetId, PinKind, Point};

pub(crate) use ask::At;
pub(crate) use pin::{is_called, is_supply_name};
pub(crate) use sort::Sort;

/// A board and its schematic, read for what they say of each other.
pub struct Circuit<'a> {
    pub(crate) board: &'a Board,
    /// In the order of the footprints of the board.
    pub(crate) parts: Vec<Part>,
    /// In the order of the nets of the board.
    pub(crate) nets: Vec<Net>,
    /// What the power symbols of the schematic call their nets, in short.
    pub(crate) power_names: HashSet<String>,
}

pub(crate) struct Part {
    pub reference: String,
    pub sort: Sort,
    /// Its symbol, footprint and value, in lower case.
    pub about: String,
    /// What the library says it is, in lower case.
    pub description: String,
    /// In ohms, farads or henries, if its value says it.
    pub amount: Option<f64>,
    /// One for each number and net. Pins without a net are left out.
    pub pins: Vec<Pin>,
}

pub(crate) struct Pin {
    pub number: Arc<str>,
    /// In capital letters, without marks. Empty when the pin has no name of its own.
    pub name: String,
    pub kind: PinKind,
    pub net: NetId,
    pub drawn: Option<DrawnAt>,
}

/// Where a pin is in the schematic.
#[derive(Clone, Copy)]
pub(crate) struct DrawnAt {
    /// The use of a sheet.
    pub page: usize,
    /// The frame round its symbol there.
    pub frame: Option<usize>,
    pub at: Point,
}

#[derive(Default)]
pub(crate) struct Net {
    /// As people write it.
    pub short: String,
    pub is_ground: bool,
    pub volts: Option<f64>,
    /// The part and the pin of it.
    pub pins: Vec<(usize, usize)>,
}
