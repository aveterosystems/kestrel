//! The texts of the silkscreen as a list for somebody to read and correct.

use ecad_model::{Board, LayerId, Schematic};

use super::{Lettering, TextKind, wanted::Wanted};
use crate::names;

/// A text the silkscreen of a board gets, for somebody to correct.
#[derive(Clone, Debug, PartialEq)]
pub struct Wording {
    /// What it is about, as [`Lettering::texts`] takes it.
    pub name: String,
    pub kind: TextKind,
    pub says: String,
}

/// What the silkscreen of a board says besides the references, or would say once it is written. Those that nothing in
/// the design gives words for are empty.
pub fn wordings(board: &Board, schematic: &Schematic) -> Vec<Wording> {
    let Ok(wanted) = Wanted::new(board, schematic, &Lettering::default()) else {
        return Vec::new();
    };
    let unknown = wanted.unknown.iter().map(|&part| Wording {
        name: board.footprints[part].reference().into(),
        kind: TextKind::Functions,
        says: String::new(),
    });
    let known = wanted.entries.iter().map(|entry| Wording {
        name: entry.marking.name(board),
        kind: TextKind::of(entry.marking.kind),
        says: ecad_text::fill_in(&entry.says, LayerId(0), None, board).text,
    });
    let mut all: Vec<Wording> = known.chain(unknown).collect();
    all.sort_by(|a, b| names::by_name(&a.name, &b.name));
    all.dedup_by(|a, b| a.name == b.name);
    all
}
