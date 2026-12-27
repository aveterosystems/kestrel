//! Copying items, on a board or to another one.

use std::sync::Arc;

use ecad_model::*;

use super::add::New;
use super::draft::Draft;
use super::foreign::Foreign;
use super::references::{letters_of, next_reference};
use super::setting::set_property;
use super::units::Units;
use super::{Error, check_place, dimension, group};
use crate::bounds::{around, body};
use crate::item::Item;
use crate::motion::{Motion, move_dimension};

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
            return Err(Error::Unfit("Part text can't be copied on its own."));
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

    /// Puts the copies on the board, moved by `by`, and gives what it put there.
    pub(super) fn paste(&self, draft: &mut Draft, by: Point) -> Result<Vec<Item>, Error> {
        check_place(by)?;
        // The layers of a loaded board are never written to, so sharing them means the same file.
        let same = Arc::ptr_eq(&self.from.layers, &draft.board.layers);
        let mut foreign = (!same).then(|| Foreign::new(&self.from, &draft.board));
        let mut copies = Vec::new();
        let mut added = Vec::new();
        for unit in &self.units {
            let original = unit.first().and_then(|i| self.from.origin(i.src(&self.from)));
            let measured = unit
                .first()
                .and_then(|&i| self.from.dimensions.get(&dimension::number(&self.from, i)?));
            let number = match same {
                true => Some(draft.number(original)),
                // The lines of a dimension stay together. Those of a text box are just lines on another board.
                false => measured.map(|_| draft.number(None)),
            };
            for &item in unit {
                let mut new = taken(&self.from, item);
                unlock(&mut new);
                if let Some(foreign) = &mut foreign {
                    foreign.settle(&mut new, draft)?;
                }
                let number = number.unwrap_or_else(|| draft.number(None));
                if let (New::Footprint(f), true) = (&mut new, same) {
                    number_texts(Arc::make_mut(f), draft);
                }
                new.set_src(Some(number));
                copies.extend(item.src(&self.from).map(|old| (old, number)));
                let copy = draft.add(new);
                draft.carry(&[copy], Motion::Shift(by));
                added.push(copy);
            }
            if let Some((number, measured)) = number.zip(measured) {
                let mut copy = measured.clone();
                move_dimension(&mut copy, Motion::Shift(by));
                Arc::make_mut(&mut draft.board.dimensions).insert(number, copy);
            }
        }
        // The lines of one dimension share their number.
        copies.dedup();
        group::copy(draft, &self.from, same, &copies);
        Ok(added)
    }
}

impl Clipboard {
    /// Puts copies on the board as an array, the first moved by `by`. With `renumber` every part that is put there
    /// gets the next free reference with its letters, as KiCad's array tool gives them.
    pub(super) fn paste_array(&self, draft: &mut Draft, by: Point, array: &Array, renumber: bool) -> Result<(), Error> {
        for (offset, turn) in array.places()? {
            let copies = self.paste(draft, by + offset)?;
            if let Array::Circle { centre, .. } = *array
                && turn != 0.0
            {
                draft.carry(
                    &copies,
                    Motion::Turn {
                        about: centre,
                        angle: turn,
                    },
                );
            }
            for item in copies.into_iter().filter(|_| renumber) {
                let Item::Footprint(n) = item else { continue };
                let Some(letters) = letters_of(draft.board.footprints[n as usize].reference()) else {
                    continue;
                };
                let reference = next_reference(&draft.board, letters);
                set_property(draft, n, "Reference", &reference.into())?;
            }
        }
        Ok(())
    }
}

/// How the copies of an array are laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Array {
    /// Rows down and columns across, each `pitch` from the one before.
    Grid { rows: u32, columns: u32, pitch: Point },
    /// Round a centre, each turned `angle` degrees further than the one before.
    Circle { count: u32, angle: f64, centre: Point },
}

/// The most copies one array makes, so a slip of the keyboard cannot fill the board.
const MOST: u32 = 1000;

impl Array {
    /// How many copies it makes.
    pub fn count(&self) -> u32 {
        match *self {
            Self::Grid { rows, columns, .. } => rows.saturating_mul(columns),
            Self::Circle { count, .. } => count,
        }
    }

    /// How far each copy is from the first, and how far it turns about the centre, or why it cannot be made.
    pub fn places(&self) -> Result<Vec<(Point, f64)>, Error> {
        if !(1..=MOST).contains(&self.count()) {
            return Err(Error::Unfit("An array can have 1 to 1000 copies."));
        }
        match *self {
            Self::Grid { pitch: Point::ZERO, .. } if self.count() > 1 => {
                Err(Error::Unfit("The copies would overlap. Enter a pitch."))
            }
            Self::Grid { rows, columns, pitch } => Ok((0..rows)
                .flat_map(|r| {
                    (0..columns).map(move |c| (Point::new(pitch.x * Nm::from(c), pitch.y * Nm::from(r)), 0.0))
                })
                .collect()),
            Self::Circle { angle, .. } if !angle.is_finite() => Err(Error::Unfit("Not a valid angle.")),
            Self::Circle { count, angle, .. } if count > 1 && (angle.rem_euclid(360.0) == 0.0) => {
                Err(Error::Unfit("The copies would overlap. Enter an angle."))
            }
            Self::Circle { count, angle, .. } => Ok((0..count).map(|k| (Point::ZERO, angle * f64::from(k))).collect()),
        }
    }
}

fn taken(board: &Board, item: Item) -> New {
    match item {
        Item::Track(n) => New::Track(board.tracks[n as usize]),
        Item::Via(n) => New::Via(board.vias[n as usize].clone()),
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
