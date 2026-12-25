//! The letters of a sheet: IBM Plex Sans Condensed, in the place and with the height of KiCad's.
//!
//! - `set`: where each letter of a text goes, and what is drawn with a pen after all
//! - `packed`: the outlines of all letters as numbers for the graphics card, which works out from them how much of
//!   each pixel a letter covers. So they are sharp at every size, and a letter is as little work as a line.

mod packed;
mod set;
#[cfg(test)]
mod tests;

pub use packed::{WIDE, packed};
pub use set::{Line, Placed, Set, set, set_in_strokes};

/// Which letters the texts of a sheet are drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lettering {
    /// IBM Plex Sans Condensed.
    #[default]
    Plex,
    /// The strokes KiCad draws.
    KiCad,
}
