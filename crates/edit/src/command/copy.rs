//! Copying items, on a board or to another one.

use std::sync::Arc;

use ecad_model::*;

use super::add::New;
use super::draft::Draft;
use super::foreign::Foreign;
use super::units::Units;
use super::{Error, check_place, group};
use crate::bounds::{around, body};
use crate::item::Item;
use crate::motion::Motion;

/// Copied items. They stay as they were when they were copied, whatever happens to the board.
#[derive(Clone, Debug)]
pub struct Clipboard {
    /// The board they are from, which costs nothing to keep.
    from: Board,
    /// Each thing alone, also when it is in a group.
    units: Vec<Vec<Item>>,
}

impl Clipboard {
    pub fn copy(board: &Board, items: &[Item]) -> Result<Self, Error> {
        if items.iter().any(|i| matches!(i, Item::Property(..))) {
            return Err(Error::Unfit("A text that belongs to a part cannot be copied alone."));
        }
        // This says why when a group cannot be copied as a whole.
        Units::to_move(board, items)?;
        Ok(Self {
            from: board.clone(),
            units: Units::each(board, items)?.all(),
        })
    }

    /// The box round the copied items, to put them where the pointer is.
    pub fn area(&self) -> Rect {
        around(self.units.iter().flatten().map(|&i| body(&self.from, i)))
    }

    pub(super) fn paste(&self, draft: &mut Draft, by: Point) -> Result<(), Error> {
        check_place(by)?;
        // The layers of a loaded board are never written to, so sharing them means the same file.
        let same = Arc::ptr_eq(&self.from.layers, &draft.board.layers);
        let mut foreign = (!same).then(|| Foreign::new(&self.from, &draft.board));
        let mut copies = Vec::new();
        for unit in &self.units {
            let original = unit.first().and_then(|i| self.from.origin(i.src(&self.from)));
            let number = same.then(|| draft.number(original));
            for &item in unit {
                let mut new = taken(&self.from, item);
                unlock(&mut new);
                if let Some(foreign) = &mut foreign {
                    foreign.settle(&mut new, draft)?;
                }
                // On another board the lines of a dimension are just lines.
                let number = number.unwrap_or_else(|| draft.number(None));
                if let (New::Footprint(f), true) = (&mut new, same) {
                    number_texts(Arc::make_mut(f), draft);
                }
                new.set_src(Some(number));
                copies.extend(item.src(&self.from).map(|old| (old, number)));
                let copy = draft.add(new);
                draft.carry(&[copy], Motion::Shift(by));
            }
        }
        // The lines of one dimension share their number.
        copies.dedup();
        group::copy(draft, &self.from, same, &copies);
        Ok(())
    }
}

fn taken(board: &Board, item: Item) -> New {
    match item {
        Item::Track(n) => New::Track(board.tracks[n as usize]),
        Item::Via(n) => New::Via(board.vias[n as usize]),
        Item::Zone(n) => New::Zone(board.zones[n as usize].clone()),
        Item::Footprint(n) | Item::Property(n, _) => New::Footprint(board.footprints[n as usize].clone()),
        Item::Shape(n) => New::Shape(board.shapes[n as usize].clone()),
        Item::Text(n) => New::Text(board.texts[n as usize].clone()),
    }
}

/// Gives the drawn properties of a copied part numbers of their own, as each can be locked alone.
fn number_texts(f: &mut Footprint, draft: &mut Draft) {
    for t in f.properties.iter_mut().filter_map(|p| p.text.as_mut()) {
        let free = t.src.is_some_and(|n| draft.board.free_texts.contains(&n));
        let number = draft.number(draft.board.origin(t.src));
        t.src = Some(number);
        if free {
            Arc::make_mut(&mut draft.board.free_texts).insert(number);
        }
    }
}

fn unlock(new: &mut New) {
    match new {
        New::Track(t) => t.locked = false,
        New::Via(v) => v.locked = false,
        New::Zone(z) => Arc::make_mut(z).locked = false,
        New::Footprint(f) => {
            let f = Arc::make_mut(f);
            f.locked = false;
            // Two parts cannot have the same one. The file gets a new one when it is saved.
            f.uuid = Arc::default();
        }
        New::Shape(_) | New::Text(_) => {}
    }
}
