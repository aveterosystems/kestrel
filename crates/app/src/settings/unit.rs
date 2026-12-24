//! The unit lengths are shown in.

use serde::{Deserialize, Serialize};

/// The unit lengths are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Unit {
    #[default]
    Mm,
    Mil,
}

impl Unit {
    pub(crate) fn name(self) -> &'static str {
        if self == Self::Mm { "mm" } else { "mil" }
    }

    /// A length in nanometres as text, without its unit.
    pub(crate) fn show(self, nm: f64, digits: usize) -> String {
        match self {
            Self::Mm => format!("{:.digits$}", nm / 1e6),
            Self::Mil => format!("{:.*}", usize::from(digits > 2), nm / 25_400.),
        }
    }

    pub(crate) fn full(self, nm: f64, digits: usize) -> String {
        format!("{} {}", self.show(nm, digits), self.name())
    }
}
