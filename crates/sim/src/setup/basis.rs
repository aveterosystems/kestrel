//! Where a figure of the setup is from, so that whoever reads an answer knows how far to trust it.

use serde::{Deserialize, Serialize};

/// Where a figure is from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Basis {
    /// The user says so, with what they noted of it.
    User(String),
    Document {
        title: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        page: String,
        /// How the figure follows from it, if it doesn't stand there just so.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    /// Nobody has said it, so it's a guess. This says why it was guessed so.
    Assumed(String),
    /// The design suggests it, such as the 3.3 V of a net called +3V3.
    Design,
}

impl Default for Basis {
    fn default() -> Self {
        Self::User(String::new())
    }
}

impl Basis {
    /// Whether the user has said it, without a word on where they have it from.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_user(&self) -> bool {
        matches!(self, Self::User(_))
    }

    pub fn is_assumed(&self) -> bool {
        matches!(self, Self::Assumed(_))
    }

    /// Such as "TPS54202 datasheet, page 5" or "Assumed: half of its peak".
    pub fn in_words(&self) -> String {
        let with = |name: &str, note: &str| match note {
            "" => name.to_owned(),
            note => format!("{name}: {note}"),
        };
        match self {
            Self::User(note) => with("User", note),
            Self::Assumed(why) => with("Assumed", why),
            Self::Design => "From the design".to_owned(),
            Self::Document { title, page, note } if page.is_empty() => with(title, note),
            Self::Document { title, page, note } => with(&format!("{title}, page {page}"), note),
        }
    }
}
