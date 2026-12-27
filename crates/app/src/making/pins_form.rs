//! What the window asks of a symbol, and the part that the answers make.

use ecad_make::symbol::{Part, from_table};

/// One thing that is asked beside the pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Detail {
    Name,
    Reference,
    Description,
    Datasheet,
}

/// What has been answered.
#[derive(Default)]
pub(super) struct PinsForm {
    name: String,
    reference: String,
    description: String,
    datasheet: String,
    /// The table of pins as it was pasted.
    pub pins: String,
}

impl PinsForm {
    pub fn words(&self, detail: Detail) -> &str {
        match detail {
            Detail::Name => &self.name,
            Detail::Reference => &self.reference,
            Detail::Description => &self.description,
            Detail::Datasheet => &self.datasheet,
        }
    }

    pub fn set(&mut self, detail: Detail, words: String) {
        *match detail {
            Detail::Name => &mut self.name,
            Detail::Reference => &mut self.reference,
            Detail::Description => &mut self.description,
            Detail::Datasheet => &mut self.datasheet,
        } = words;
    }

    /// The part that the answers describe. An error says which line of the table can't be read.
    pub fn part(&self) -> Result<Part, String> {
        let pins = from_table(&self.pins)?;
        Ok(Part {
            // The pins can be drawn before it has a name.
            name: match self.name.trim() {
                "" => NEW_NAME.into(),
                name => name.into(),
            },
            reference: self.reference.clone(),
            description: self.description.clone(),
            datasheet: self.datasheet.clone(),
            pins,
            ..Default::default()
        })
    }
}

/// What a symbol without a name is called.
pub(super) const NEW_NAME: &str = "New_symbol";
