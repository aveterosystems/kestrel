//! What a column of the parts list shows of a part.

use ecad_model::{Board, Footprint, LayerId};
use serde::{Deserialize, Serialize};

/// What the column for it says of a part that is not fitted.
pub(super) const NOT_FITTED: &str = "DNF";

/// A column of the parts list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    /// The references of all parts of the kind.
    References,
    Quantity,
    Value,
    /// The footprint's name without its library.
    Footprint,
    Description,
    /// `DNF` for parts that are not fitted.
    DoNotFit,
    /// A property of the parts, such as the maker's part number.
    Property(String),
}

impl Column {
    /// What a list has unless something else is asked for.
    pub const USUAL: [Self; 5] = [
        Self::References,
        Self::Quantity,
        Self::Value,
        Self::Footprint,
        Self::DoNotFit,
    ];

    /// The columns that every design has.
    pub(super) const FIXED: [Self; 6] = [
        Self::Quantity,
        Self::References,
        Self::Value,
        Self::Footprint,
        Self::Description,
        Self::DoNotFit,
    ];

    pub fn title(&self) -> &str {
        match self {
            Self::References => "References",
            Self::Quantity => "Quantity",
            Self::Value => "Value",
            Self::Footprint => "Footprint",
            Self::Description => "Description",
            Self::DoNotFit => "Do not fit",
            Self::Property(name) => name,
        }
    }

    /// What a part has here. A property is looked for under all of `names`.
    pub(super) fn of(&self, part: &Footprint, names: &[String], board: &Board) -> String {
        let text = match self {
            Self::References | Self::Quantity => "",
            Self::Value => part.value(),
            Self::Footprint => package(part),
            Self::Description => description(part),
            Self::DoNotFit if part.flags.do_not_fit => NOT_FITTED,
            Self::DoNotFit => "",
            Self::Property(_) => first_filled(part, names),
        };
        filled(text, part, board)
    }
}

/// The footprint's name without its library.
pub(super) fn package(part: &Footprint) -> &str {
    part.library.rsplit(':').next().unwrap_or("")
}

/// What the schematic says of the part, or else what the footprint is.
fn description(part: &Footprint) -> &str {
    let own = part.property("Description").filter(|text| !text.is_empty());
    own.or(part.description.as_deref()).unwrap_or("")
}

/// What the part has under the first of these names that says something.
pub(super) fn first_filled<'a>(part: &'a Footprint, names: &[String]) -> &'a str {
    let mut texts = names.iter().filter_map(|name| part.property(name));
    texts.find(|text| !text.is_empty()).unwrap_or("")
}

/// A text of a part with its variables filled in.
pub(super) fn filled(text: &str, part: &Footprint, board: &Board) -> String {
    ecad_text::fill_in(text, LayerId(0), Some(part), board).text
}
