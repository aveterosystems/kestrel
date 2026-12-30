//! Things that something is wrong with.

use super::Item;

/// A thing that a check has found at fault, which is striped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fault {
    pub item: Item,
    /// Or only a warning.
    pub is_error: bool,
}
