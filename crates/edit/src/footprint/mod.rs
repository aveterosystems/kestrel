//! Every change to a footprint of a library by itself, for the footprint editor, as a command that can be undone.
//!
//! The footprint stands at the origin, unturned, so places in it are places on the drawing. A [`Command`] says what to
//! do to which [`Item`]s, [`Command::on`] gives the footprint as it would be, and [`History::apply`] makes a step of
//! it. A footprint is small, so a step keeps the whole footprint before and after.
//!
//! - `command`: the commands, and moving, turning, deleting, copying and adding
//! - `setting`: one property of pads, drawings or texts
//! - `array`: pads in rows and grids, and numbering them anew
//! - `history`: the steps that are done and undone

mod array;
mod command;
mod history;
mod setting;
#[cfg(test)]
mod tests;

pub use array::{Order, next_number};
pub use command::{Command, New, Outcome};
pub use history::History;
pub use setting::{PadSetting, Setting, first_point, pad_layers};

/// Something in a footprint, by its place in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Pad(u32),
    Shape(u32),
    /// A text that is not a property.
    Text(u32),
    /// A property that is drawn, such as the reference.
    Property(u32),
}
