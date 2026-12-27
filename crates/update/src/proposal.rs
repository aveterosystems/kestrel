//! What an update would change, as a list to accept from.

use std::sync::Arc;

use ecad_check::parity::{Change, Difference};
use ecad_model::{Board, LibraryFootprints};

use crate::back::Back;
use crate::nets::{is_loose, net_of};
use crate::{obstacle::obstacle, sentences};

/// The footprints that differences bring to the board, by library and name, for looking them up.
pub fn new_footprints(differences: &[Difference]) -> Vec<Arc<str>> {
    let names = differences.iter().filter_map(|difference| match &difference.change {
        Change::Add => Some(difference.part.as_ref()?.footprint.as_str()),
        Change::Replace(name) => Some(name),
        _ => None,
    });
    names.map(Arc::from).collect()
}

/// What a change is about. Lists show them in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Add,
    Remove,
    Replace,
    Rename,
    Link,
    Value,
    Field,
    Mark,
    Connect,
    MoveToNet,
    Disconnect,
    /// Units of a part change places, in the schematic.
    SwapUnits,
    /// Pins of a symbol change places, in the schematic.
    SwapPins,
    /// Nothing on the board puts it right, or nothing in the schematic when it is updated from the board.
    ElseWhere,
}

/// One change to accept or refuse.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub kind: Kind,
    pub difference: Difference,
    /// What it is about, such as `R1 pin 2`.
    pub subject: String,
    /// What it would do, in a few words.
    pub note: String,
    /// What it means for the board, in a sentence.
    pub meaning: String,
    /// Why it cannot be done, in a sentence. Such a change must not be accepted.
    pub obstacle: Option<String>,
    /// What it does to the schematic, when the schematic is updated from the board. `None` for the board.
    pub back: Option<Back>,
}

impl Kind {
    pub const ALL: [Self; 14] = [
        Self::Add,
        Self::Remove,
        Self::Replace,
        Self::Rename,
        Self::Link,
        Self::Value,
        Self::Field,
        Self::Mark,
        Self::Connect,
        Self::MoveToNet,
        Self::Disconnect,
        Self::SwapUnits,
        Self::SwapPins,
        Self::ElseWhere,
    ];

    /// What to call a list of them.
    pub fn title(self) -> &'static str {
        match self {
            Self::Add => "Add",
            Self::Remove => "Remove",
            Self::Replace => "Replace footprint",
            Self::Rename => "Rename",
            Self::Link => "Link to symbol",
            Self::Value => "Change value",
            Self::Field => "Change field",
            Self::Mark => "Change attribute",
            Self::Connect => "Connect",
            Self::MoveToNet => "Change net",
            Self::Disconnect => "Disconnect",
            Self::SwapUnits => "Swap units",
            Self::SwapPins => "Swap pins",
            Self::ElseWhere => "Fix in the schematic",
        }
    }

    fn of(difference: &Difference, board: &Board) -> Self {
        match &difference.change {
            Change::Add => Self::Add,
            Change::Remove | Change::RemoveRepeated(_) => Self::Remove,
            Change::Replace(_) => Self::Replace,
            Change::Rename(_) => Self::Rename,
            Change::Link(_) => Self::Link,
            Change::SetValue(_) => Self::Value,
            Change::SetField { .. } => Self::Field,
            Change::SetMark(..) => Self::Mark,
            Change::MoveToNet { pad, net } => {
                let was_loose = is_loose(net_of(difference, *pad, board));
                match is_loose(net.as_deref().unwrap_or("")) {
                    true if !was_loose => Self::Disconnect,
                    false if was_loose => Self::Connect,
                    _ => Self::MoveToNet,
                }
            }
            Change::MissingPad { .. } | Change::OddFootprint(_) => Self::ElseWhere,
        }
    }
}

impl Proposal {
    /// Every difference as a change to accept, sorted by kind. `footprints` must have been looked up for the parts to
    /// add and to replace.
    pub fn list(differences: Vec<Difference>, board: &Board, footprints: &LibraryFootprints) -> Vec<Self> {
        let mut all: Vec<Self> = differences
            .into_iter()
            .map(|difference| {
                let obstacle = obstacle(&difference, board, footprints);
                Self {
                    kind: Kind::of(&difference, board),
                    subject: sentences::subject(&difference, board),
                    note: sentences::note(&difference, board),
                    // What it would do is no use to know when it cannot be done.
                    meaning: match obstacle {
                        Some(_) => difference.text.clone(),
                        None => sentences::meaning(&difference),
                    },
                    obstacle,
                    difference,
                    back: None,
                }
            })
            .collect();
        all.sort_by_key(|p| p.kind);
        all
    }

    /// Whether to accept it unless the user says otherwise. Taking parts away is asked for, never assumed.
    pub fn is_usual(&self) -> bool {
        self.obstacle.is_none() && self.kind != Kind::Remove
    }
}
