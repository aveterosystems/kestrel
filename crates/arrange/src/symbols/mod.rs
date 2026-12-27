//! How much room symbols, their fields and labels take on the sheet.
//!
//! `body` measures a symbol as it stands, `texts` a piece of text, `fields` finds places for the reference and the
//! value, and `outline` puts these together for a part that has no place yet. `flags` measures labels and the
//! symbols of supplies, which stand for a name.

mod body;
mod fields;
mod flags;
mod outline;
mod texts;

pub(crate) use body::{Body, stand_in};
pub(crate) use fields::Shown;
pub(crate) use flags::{Flag, Mark, Reach, SUPPLY_LABEL, Says, label_of, label_room, value_of};
pub(crate) use outline::{Outline, Turn, outlines};
pub(crate) use texts::{SIZE, extent, letters};
