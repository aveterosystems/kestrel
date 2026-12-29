//! Things on a sheet that something is wrong with.

use ecad_model::Point;
use ecad_nets::Item;

/// A thing that a check has found at fault, which has a wavy line under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetFault {
    pub item: Item,
    /// Where on it, which matters for long wires.
    pub at: Point,
    /// Or only a warning.
    pub is_error: bool,
}
