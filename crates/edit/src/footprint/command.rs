//! What can be done to a footprint, and the commands that move, turn, delete, copy and add.

use std::sync::Arc;

use ecad_model::*;

use super::{Item, Order, Setting, array, setting};
use crate::Error;
use crate::motion::{Motion, Sides, move_part_text, move_shape};

/// One change to a footprint. Places are in nanometres from its origin, angles in degrees, anticlockwise.
#[derive(Clone, Debug)]
pub enum Command {
    Move {
        items: Vec<Item>,
        by: Point,
    },
    Rotate {
        items: Vec<Item>,
        angle: f64,
        about: Point,
    },
    /// Properties stay, as every footprint keeps its reference and value.
    Delete {
        items: Vec<Item>,
    },
    Duplicate {
        items: Vec<Item>,
        by: Point,
    },
    Add(Vec<New>),
    /// Items that do not have the setting stay as they are.
    Set {
        items: Vec<Item>,
        to: Setting,
    },
    /// Copies of a pad in `columns` by `rows`, `pitch` apart, numbered on from it. The pad itself is the first.
    Array {
        pad: Item,
        columns: u32,
        rows: u32,
        pitch: Point,
    },
    /// Numbers the pads from `first` on, in `order`.
    Renumber {
        items: Vec<Item>,
        first: Arc<str>,
        order: Order,
    },
    Describe(Option<Arc<str>>),
    /// Gives the footprint another name, and its value too where that was the name, as KiCad makes it.
    Rename(Arc<str>),
    /// The 3D models of the part, in place of those it has.
    Models(Vec<Model3d>),
}

/// Something new for a footprint.
#[derive(Clone, Debug)]
pub enum New {
    Pad(Box<Pad>),
    Shape(Shape),
    Text(Text),
}

/// The footprint after a command, and what to select then.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub footprint: Footprint,
    pub selected: Vec<Item>,
}

/// Said of an item that is not in the footprint, which only a selection of an older footprint can name.
pub(super) const GONE: Error = Error::Unfit("Part of the selection no longer exists.");

impl Command {
    /// What the step is called in the history.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Move { .. } => "Move",
            Self::Rotate { .. } => "Rotate",
            Self::Delete { .. } => "Delete",
            Self::Duplicate { .. } => "Duplicate",
            Self::Add(new) => match new.first() {
                Some(New::Pad(_)) => "Place pad",
                Some(New::Text(_)) => "Place text",
                _ => "Draw",
            },
            Self::Set { to, .. } => to.name(),
            Self::Array { .. } => "Pad array",
            Self::Renumber { .. } => "Renumber pads",
            Self::Describe(_) => "Change the description",
            Self::Rename(_) => "Rename",
            Self::Models(_) => "Change the 3D model",
        }
    }

    /// The footprint as it would be after the command. `layers` are those it was read for.
    pub fn on(&self, f: &Footprint, layers: &[Layer]) -> Result<Outcome, Error> {
        let mut f = f.clone();
        let selected = match self {
            Self::Move { items, by } => moved(&mut f, items, Motion::Shift(*by))?,
            Self::Rotate { items, angle, about } => moved(
                &mut f,
                items,
                Motion::Turn {
                    about: *about,
                    angle: *angle,
                },
            )?,
            Self::Delete { items } => delete(&mut f, items)?,
            Self::Duplicate { items, by } => {
                let copies = items.iter().map(|&i| copy(&f, i, *by)).collect::<Result<Vec<_>, _>>()?;
                add(&mut f, copies.into_iter().flatten().collect())?
            }
            Self::Add(new) => add(&mut f, new.clone())?,
            Self::Set { items, to } => {
                setting::set(&mut f, items, to, layers)?;
                items.clone()
            }
            Self::Array {
                pad,
                columns,
                rows,
                pitch,
            } => array::array(&mut f, *pad, (*columns, *rows), *pitch)?,
            Self::Renumber { items, first, order } => {
                array::renumber(&mut f, items, first, *order)?;
                items.clone()
            }
            Self::Describe(words) => {
                f.description = words.clone().filter(|w| !w.trim().is_empty());
                vec![]
            }
            Self::Rename(name) => {
                rename(&mut f, name)?;
                vec![]
            }
            Self::Models(models) => {
                f.models = models.clone();
                vec![]
            }
        };
        Ok(Outcome { footprint: f, selected })
    }
}

/// Every item that is selected, checked to be there.
pub(super) fn check(f: &Footprint, items: &[Item]) -> Result<(), Error> {
    let has = |n: u32, len: usize| (n as usize) < len;
    let there = |item: &Item| match *item {
        Item::Pad(n) => has(n, f.pads.len()),
        Item::Shape(n) => has(n, f.shapes.len()),
        Item::Text(n) => has(n, f.texts.len()),
        Item::Property(n) => f.properties.get(n as usize).is_some_and(|p| p.text.is_some()),
    };
    if items.iter().all(there) { Ok(()) } else { Err(GONE) }
}

fn moved(f: &mut Footprint, items: &[Item], motion: Motion) -> Result<Vec<Item>, Error> {
    check(f, items)?;
    // Nothing here goes to the other side, so no layer has to be known.
    let sides = Sides::default();
    let still = Placement::default();
    for &item in items {
        match item {
            Item::Pad(n) => {
                let pad = &mut f.pads[n as usize];
                pad.at = motion.point(pad.at);
                pad.angle = motion.angle(pad.angle);
            }
            Item::Shape(n) => move_shape(&mut f.shapes[n as usize], motion, &sides),
            Item::Text(n) => move_part_text(&mut f.texts[n as usize], false, &still, motion, &sides),
            Item::Property(n) => {
                if let Some(text) = &mut f.properties[n as usize].text {
                    move_part_text(text, false, &still, motion, &sides);
                }
            }
        }
    }
    Ok(items.to_vec())
}

fn delete(f: &mut Footprint, items: &[Item]) -> Result<Vec<Item>, Error> {
    check(f, items)?;
    let mut items = items.to_vec();
    // From the back, so that the numbers of the rest still hold.
    items.sort_unstable_by(|a, b| b.cmp(a));
    items.dedup();
    for item in items {
        match item {
            Item::Pad(n) => drop(f.pads.remove(n as usize)),
            Item::Shape(n) => drop(f.shapes.remove(n as usize)),
            Item::Text(n) => drop(f.texts.remove(n as usize)),
            Item::Property(_) => {}
        }
    }
    Ok(vec![])
}

/// A new copy of an item, moved by `by`. Properties have none.
fn copy(f: &Footprint, item: Item, by: Point) -> Result<Option<New>, Error> {
    check(f, &[item])?;
    let mut copy = f.clone();
    moved(&mut copy, &[item], Motion::Shift(by))?;
    Ok(match item {
        Item::Pad(n) => Some(New::Pad(Box::new(copy.pads.swap_remove(n as usize)))),
        Item::Shape(n) => Some(New::Shape(copy.shapes.swap_remove(n as usize))),
        Item::Text(n) => Some(New::Text(copy.texts.swap_remove(n as usize))),
        Item::Property(_) => None,
    })
}

pub(super) fn add(f: &mut Footprint, new: Vec<New>) -> Result<Vec<Item>, Error> {
    let mut selected = Vec::with_capacity(new.len());
    for new in new {
        let item = match new {
            New::Pad(mut pad) => {
                setting::check_pad(&pad)?;
                pad.src = None;
                f.pads.push(*pad);
                Item::Pad(f.pads.len() as u32 - 1)
            }
            New::Shape(mut shape) => {
                shape.src = None;
                f.shapes.push(shape);
                Item::Shape(f.shapes.len() as u32 - 1)
            }
            New::Text(mut text) => {
                if text.text.trim().is_empty() {
                    return Err(Error::Unfit("The text can't be empty."));
                }
                text.src = None;
                f.texts.push(text);
                Item::Text(f.texts.len() as u32 - 1)
            }
        };
        selected.push(item);
    }
    Ok(selected)
}

/// A footprint's name is that of its file, so it cannot be empty or hold what a file name cannot.
fn rename(f: &mut Footprint, name: &Arc<str>) -> Result<(), Error> {
    if name.trim().is_empty() || name.contains(['/', '\\', ':']) {
        return Err(Error::Unfit("A footprint name can't be empty or contain / \\ or :."));
    }
    let old = std::mem::replace(&mut f.library, name.clone());
    let value = f.properties.iter_mut().find(|p| &*p.name == "Value");
    if let Some(value) = value.filter(|v| v.value == old) {
        value.value = name.clone();
        if let Some(text) = &mut value.text {
            text.text = name.clone();
        }
    }
    Ok(())
}
