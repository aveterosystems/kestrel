//! One change between two versions.

use ecad_check::erc::Spot;
use ecad_edit::Item;

/// What kind of thing changed, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Part,
    Net,
    Track,
    Via,
    Area,
    Drawing,
}

impl Kind {
    /// Its name, as the Kind column shows it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Part => "Part",
            Self::Net => "Net",
            Self::Track => "Track",
            Self::Via => "Via",
            Self::Area => "Area",
            Self::Drawing => "Drawing",
        }
    }
}

/// What became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum How {
    Added,
    Removed,
    Changed,
}

impl How {
    pub fn word(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::Changed => "Changed",
        }
    }
}

/// Where it is, in the earlier version and in the one now. What was added is only now, and what was removed only
/// in the earlier one.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Board {
        before: Option<Item>,
        now: Option<Item>,
    },
    /// The symbols of a part, on the uses of their sheets.
    Sheet {
        before: Vec<Spot>,
        now: Vec<Spot>,
    },
    /// A net, by its name as the file has it, wherever it is.
    Net(String),
}

/// One thing that was added, removed or changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub kind: Kind,
    pub how: How,
    /// Such as `R1`, `GND` or `Track on F.Cu`.
    pub name: String,
    /// What changed, such as `Value 10k to 4k7, moved 1.27 mm`. Empty for what was added or removed.
    pub what: String,
    pub place: Place,
}

/// The same list in the order it is shown: by kind, then what became of it, then by name.
pub(crate) fn in_order(mut all: Vec<Difference>) -> Vec<Difference> {
    all.sort_by(|a, b| {
        (a.kind, a.how)
            .cmp(&(b.kind, b.how))
            .then_with(|| natural(&a.name, &b.name))
    });
    all
}

/// `R2` before `R10`.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| {
        let digits = s.trim_end_matches(|c: char| c.is_ascii_digit());
        (digits.to_owned(), s[digits.len()..].parse::<u64>().unwrap_or(0))
    };
    split(a).cmp(&split(b)).then_with(|| a.cmp(b))
}
