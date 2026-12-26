//! The unit lengths are shown in.

use serde::{Deserialize, Serialize};

/// The unit lengths are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
        let text = match self {
            Self::Mm => format!("{:.digits$}", nm / 1e6),
            Self::Mil => format!("{:.*}", usize::from(digits > 2), nm / 25_400.),
        };
        // An empty sum is minus zero, and a little below nothing rounds to it.
        match text.strip_prefix('-') {
            Some(zero) if zero.chars().all(|c| matches!(c, '0' | '.')) => zero.to_owned(),
            _ => text,
        }
    }

    /// The same to a thousandth of a millimetre or a tenth of a mil, without the noughts that say nothing.
    pub(crate) fn short(self, nm: f64) -> String {
        let text = self.show(nm, 3);
        let short = text.trim_end_matches('0');
        if short.ends_with('.') {
            format!("{short}0")
        } else {
            short.to_owned()
        }
    }

    pub(crate) fn full(self, nm: f64, digits: usize) -> String {
        format!("{} {}", self.show(nm, digits), self.name())
    }
}
