//! Every change to a symbol of a library by itself, for the symbol editor, as a command that can be undone.
//!
//! The symbol stands at the origin, unturned, with y pointing down as everywhere in the model. A symbol is drawn in
//! units, each in one or two body styles. A [`UnitDef`] with unit 0 is shared by every unit, and one with body 0 by
//! both body styles. A [`Command`] says what to do to which [`Item`]s, [`Command::on`] gives the symbol as it would be,
//! and [`History::apply`] makes a step of it.
//!
//! - `command`: the commands, and moving, turning, deleting, copying and adding
//! - `setting`: one property of pins, drawings, texts or fields
//! - `pins`: rows of pins, and the numbers and names they count on with
//! - `units`: adding and taking away units and the alternate body style, and which units are interchangeable
//! - `whole`: what is said of the symbol as a whole, its fields, and the other functions of its pins
//! - `history`: the steps that are done and undone

mod command;
mod history;
mod pins;
mod setting;
#[cfg(test)]
mod tests;
mod units;
mod whole;

pub use command::{Command, New, Outcome};
pub use history::History;
pub use pins::{counted, next_free_number};
pub use setting::Setting;
pub use units::{LOCKED, is_interchangeable, shows, unit_count, unit_letters};
pub use whole::{MANDATORY, SymbolSetting, new_symbol};

use ecad_model::UnitDef;

/// Something in a symbol. Pins, shapes and texts are by the place of their unit in [`ecad_model::SymbolDef::units`]
/// and their place in that unit's list; fields by their place in the symbol's properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Pin(u32, u32),
    Shape(u32, u32),
    Text(u32, u32),
    Field(u32),
}

impl Item {
    /// The place of the unit it is in, if it is in one.
    pub fn unit(self) -> Option<u32> {
        match self {
            Self::Pin(u, _) | Self::Shape(u, _) | Self::Text(u, _) => Some(u),
            Self::Field(_) => None,
        }
    }
}

/// The drawing of the unit `unit` in the body style `body`, which is where new things go.
pub(crate) fn own_unit(units: &[UnitDef], unit: u32, body: u32) -> Option<usize> {
    units.iter().position(|u| u.unit == unit && u.body == body)
}
