//! What the board asks of vias beyond clearances and sizes: how their holes are closed, whether they may be in a pad,
//! how deep they may be for their width, and how many microvias may stand on each other.
//!
//! - `protection`: how the hole of a via is closed, with what it leaves to the board, and the types of IPC-4761
//! - `in_pad`: which pads a via is in, and whether it may be
//! - `under_part`: which pads take the heat of a part down into the board
//! - `aspect`: how deep a hole is for its width, and how deep it may be

mod aspect;
mod in_pad;
mod protection;
#[cfg(test)]
mod tests;
mod under_part;

use crate::Rules;

pub use aspect::AspectRatio;
pub use in_pad::InPad;
pub use protection::{IPC_4761, Ipc4761, cover_of, is_filled_and_capped};
pub use under_part::is_under_part;

impl Rules {
    /// How many microvias may stand on each other. One means that they must be staggered. `None` for any number.
    pub fn stacked_microvias(&self) -> Option<u8> {
        self.board().via_rules.stacked_microvias
    }
}
