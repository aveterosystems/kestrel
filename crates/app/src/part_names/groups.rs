//! The parts of a board by the sheet they are drawn on, by the framed block of a sheet, or by kind.

use std::collections::{BTreeMap, HashMap};

use ecad_parts::Family;

use crate::design::Design;

/// What parts are put together by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum NamesBy {
    #[default]
    Sheet,
    Block,
    Kind,
}

impl NamesBy {
    pub(super) const ALL: [(Self, &str); 3] = [(Self::Sheet, "Sheet"), (Self::Block, "Block"), (Self::Kind, "Kind")];
}

/// Parts that go together, by their numbers on the board.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NameGroup {
    pub name: String,
    pub parts: Vec<usize>,
}

const NOT_DRAWN: &str = "Not in the schematic";

/// Every part that is listed, once. Sheets and blocks are in the order of the schematic, and what is on none is last.
pub(super) fn groups(design: &Design, by: NamesBy) -> Vec<NameGroup> {
    let reference = |part: usize| design.board.footprints[part].reference();
    let parts = &design.facts.part_list;
    match by {
        NamesBy::Kind => gathered(parts, |part| {
            let family = Family::of(reference(part));
            (family as usize, family.label().to_owned())
        }),
        NamesBy::Sheet => gathered(parts, |part| on_sheet(design, reference(part))),
        NamesBy::Block => {
            let blocks = ecad_arrange::blocks(&design.schematic);
            let of: HashMap<&str, usize> = (0..)
                .zip(&blocks)
                .flat_map(|(n, block)| block.parts.iter().map(move |part| (&**part, n)))
                .collect();
            // The sheets that have blocks also have parts outside of them.
            let framed: Vec<usize> = of.keys().filter_map(|part| design.sheet_of(part)).collect();
            gathered(parts, |part| {
                let part = reference(part);
                let (sheet, name) = on_sheet(design, part);
                match of.get(part) {
                    Some(&block) => (block, blocks[block].title.to_string()),
                    None if framed.contains(&sheet) => (blocks.len() + sheet, format!("Rest of {name}")),
                    None => (sheet.saturating_add(blocks.len()), name),
                }
            })
        }
    }
}

/// The place of a part's sheet among all, and its name.
fn on_sheet(design: &Design, reference: &str) -> (usize, String) {
    let sheet = design.sheet_of(reference);
    sheet.map_or((usize::MAX, NOT_DRAWN.to_owned()), |sheet| {
        (sheet, design.sheet_name(sheet).to_owned())
    })
}

/// Puts parts together that have the same place, in the order of those places.
fn gathered(parts: &[usize], place: impl Fn(usize) -> (usize, String)) -> Vec<NameGroup> {
    let mut all: BTreeMap<(usize, String), Vec<usize>> = BTreeMap::new();
    for &part in parts {
        all.entry(place(part)).or_default().push(part);
    }
    let group = |((_, name), parts)| NameGroup { name, parts };
    all.into_iter().map(group).collect()
}
