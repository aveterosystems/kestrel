//! What can be done to a symbol, and the commands that move, turn, delete, copy and add.

use std::sync::Arc;

use ecad_model::*;

use super::{Item, Setting, SymbolSetting, own_unit, pins, setting, units, whole};
use crate::Error;

/// One change to a symbol. Places are in nanometres from its origin, with y pointing down.
#[derive(Clone, Debug)]
pub enum Command {
    Move {
        items: Vec<Item>,
        by: Point,
    },
    /// A quarter turn anticlockwise about a point.
    Rotate {
        items: Vec<Item>,
        about: Point,
    },
    /// The mandatory fields stay, as every symbol keeps them.
    Delete {
        items: Vec<Item>,
    },
    /// Copies of pins take the next free numbers.
    Duplicate {
        items: Vec<Item>,
        by: Point,
    },
    /// New things for the unit `unit` in the body style `body`, which is made if it is not there.
    Add {
        unit: u32,
        body: u32,
        new: Vec<New>,
    },
    /// Things that do not have the setting stay as they are.
    Set {
        items: Vec<Item>,
        to: Setting,
    },
    /// `count` pins in a row from a pin, which is the first: each `step` from the one before, with its number
    /// `numbers` on from that one's, and its name counted on too when it ends in a number.
    PinRow {
        pin: Item,
        count: u32,
        step: Point,
        numbers: i64,
    },
    AddField(Arc<str>),
    Symbol(SymbolSetting),
    /// A unit after the last, as a copy of the unit `copy` with pins numbered on, or else with nothing in it.
    AddUnit {
        copy: Option<u32>,
    },
    /// Takes a unit away, and the units after it move up one.
    RemoveUnit(u32),
    /// Gives the symbol the alternate body style, De Morgan's, as a copy of the usual one; or takes it away.
    BodyStyles(bool),
    /// Another function for the pins with this number.
    AddAlternate(Arc<str>),
    SetAlternate(usize, PinFunction),
    RemoveAlternate(usize),
}

/// Something new for a symbol.
#[derive(Clone, Debug)]
pub enum New {
    Pin(PinDef),
    Shape(SchShape),
    Text(SchText),
}

/// The symbol after a command, and what to select then.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub symbol: SymbolDef,
    pub selected: Vec<Item>,
}

/// Said of an item that is not in the symbol, which only a selection of an older symbol can name.
pub(super) const GONE: Error = Error::Unfit("Something selected is no longer there.");

impl Command {
    /// What the step is called in the history.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Move { .. } => "Move",
            Self::Rotate { .. } => "Rotate",
            Self::Delete { .. } => "Delete",
            Self::Duplicate { .. } => "Duplicate",
            Self::Add { new, .. } => match new.first() {
                Some(New::Pin(_)) => "Place pin",
                Some(New::Text(_)) => "Place text",
                _ => "Draw",
            },
            Self::Set { to, .. } => to.name(),
            Self::PinRow { .. } => "Pin row",
            Self::AddField(_) => "Add field",
            Self::Symbol(to) => to.name(),
            Self::AddUnit { .. } => "Add unit",
            Self::RemoveUnit(_) => "Remove unit",
            Self::BodyStyles(_) => "Change body styles",
            Self::AddAlternate(_) | Self::SetAlternate(..) | Self::RemoveAlternate(_) => "Change alternate functions",
        }
    }

    /// The symbol as it would be after the command.
    pub fn on(&self, s: &SymbolDef) -> Result<Outcome, Error> {
        let mut s = s.clone();
        let selected = match self {
            Self::Move { items, by } => moved(&mut s, items, |p| p + *by, false)?,
            Self::Rotate { items, about } => moved(&mut s, items, |p| (p - *about).rotated(90.0) + *about, true)?,
            Self::Delete { items } => delete(&mut s, items)?,
            Self::Duplicate { items, by } => duplicate(&mut s, items, *by)?,
            Self::Add { unit, body, new } => add(&mut s, *unit, *body, new.clone())?,
            Self::Set { items, to } => setting::set(&mut s, items, to)?,
            Self::PinRow {
                pin,
                count,
                step,
                numbers,
            } => pins::row(&mut s, *pin, *count, *step, *numbers)?,
            Self::AddField(name) => vec![whole::add_field(&mut s, name)?],
            Self::Symbol(to) => {
                whole::set(&mut s, to)?;
                vec![]
            }
            Self::AddUnit { copy } => units::add(&mut s, *copy)?,
            Self::RemoveUnit(unit) => units::remove(&mut s, *unit).map(|()| vec![])?,
            Self::BodyStyles(on) => units::body_styles(&mut s, *on).map(|()| vec![])?,
            Self::AddAlternate(pin) => whole::add_alternate(&mut s, pin).map(|()| vec![])?,
            Self::SetAlternate(at, to) => whole::set_alternate(&mut s, *at, to.clone()).map(|()| vec![])?,
            Self::RemoveAlternate(at) => whole::remove_alternate(&mut s, *at).map(|()| vec![])?,
        };
        Ok(Outcome { symbol: s, selected })
    }
}

/// Every item that is selected, checked to be there.
pub(super) fn check(s: &SymbolDef, items: &[Item]) -> Result<(), Error> {
    let unit = |u: u32| s.units.get(u as usize);
    let there = |item: &Item| match *item {
        Item::Pin(u, k) => unit(u).is_some_and(|u| (k as usize) < u.pins.len()),
        Item::Shape(u, k) => unit(u).is_some_and(|u| (k as usize) < u.shapes.len()),
        Item::Text(u, k) => unit(u).is_some_and(|u| (k as usize) < u.texts.len()),
        Item::Field(k) => (k as usize) < s.properties.len(),
    };
    if items.iter().all(there) { Ok(()) } else { Err(GONE) }
}

/// Moves every point of the items. `turns` is a quarter turn, which also turns pins and texts.
fn moved(s: &mut SymbolDef, items: &[Item], go: impl Fn(Point) -> Point, turns: bool) -> Result<Vec<Item>, Error> {
    check(s, items)?;
    let turn_text = |t: &mut SchText| {
        t.at = go(t.at);
        if turns {
            // Texts in symbols read from the left or from below, so they lie flat or stand up.
            t.angle = if t.angle.rem_euclid(180.0) == 0.0 { 90.0 } else { 0.0 };
        }
    };
    for &item in items {
        match item {
            Item::Pin(u, k) => {
                let pin = &mut s.units[u as usize].pins[k as usize];
                pin.at = go(pin.at);
                if turns {
                    pin.angle = (pin.angle + 90.0).rem_euclid(360.0);
                }
            }
            Item::Shape(u, k) => s.units[u as usize].shapes[k as usize].kind.each_point(|p| *p = go(*p)),
            Item::Text(u, k) => turn_text(&mut s.units[u as usize].texts[k as usize]),
            Item::Field(k) => turn_text(&mut s.properties[k as usize].text),
        }
    }
    Ok(items.to_vec())
}

fn delete(s: &mut SymbolDef, items: &[Item]) -> Result<Vec<Item>, Error> {
    check(s, items)?;
    let mut items = items.to_vec();
    // From the back, so that the numbers of the rest still hold.
    items.sort_unstable_by(|a, b| b.cmp(a));
    items.dedup();
    for item in items {
        match item {
            Item::Pin(u, k) => drop(s.units[u as usize].pins.remove(k as usize)),
            Item::Shape(u, k) => drop(s.units[u as usize].shapes.remove(k as usize)),
            Item::Text(u, k) => drop(s.units[u as usize].texts.remove(k as usize)),
            Item::Field(k) if whole::is_mandatory(&s.properties[k as usize].name) => {}
            Item::Field(k) => drop(s.properties.remove(k as usize)),
        }
    }
    Ok(vec![])
}

/// Copies in the units of what they copy. Fields are not copied.
fn duplicate(s: &mut SymbolDef, items: &[Item], by: Point) -> Result<Vec<Item>, Error> {
    check(s, items)?;
    let mut selected = vec![];
    for &item in items {
        let Some(u) = item.unit() else { continue };
        let unit = &s.units[u as usize];
        let new = match item {
            Item::Pin(_, k) => New::Pin(PinDef {
                at: unit.pins[k as usize].at + by,
                number: pins::next_free_number(s),
                ..unit.pins[k as usize].clone()
            }),
            Item::Shape(_, k) => {
                let mut shape = unit.shapes[k as usize].clone();
                shape.kind.each_point(|p| *p = *p + by);
                New::Shape(shape)
            }
            Item::Text(_, k) => New::Text(SchText {
                at: unit.texts[k as usize].at + by,
                ..unit.texts[k as usize].clone()
            }),
            Item::Field(_) => continue,
        };
        let (unit, body) = (unit.unit, unit.body);
        selected.extend(add(s, unit, body, vec![new])?);
    }
    Ok(selected)
}

pub(super) fn add(s: &mut SymbolDef, unit: u32, body: u32, new: Vec<New>) -> Result<Vec<Item>, Error> {
    let u = match own_unit(&s.units, unit, body) {
        Some(u) => u,
        None => {
            s.units.push(UnitDef {
                unit,
                body,
                ..UnitDef::default()
            });
            s.units.len() - 1
        }
    };
    let place = &mut s.units[u];
    let mut selected = Vec::with_capacity(new.len());
    for new in new {
        selected.push(match new {
            New::Pin(pin) => {
                setting::check_pin(&pin)?;
                place.pins.push(pin);
                Item::Pin(u as u32, place.pins.len() as u32 - 1)
            }
            New::Shape(mut shape) => {
                shape.src = None;
                place.shapes.push(shape);
                Item::Shape(u as u32, place.shapes.len() as u32 - 1)
            }
            New::Text(mut text) => {
                if text.text.trim().is_empty() {
                    return Err(Error::Unfit("A text needs something to say."));
                }
                text.src = None;
                place.texts.push(text);
                Item::Text(u as u32, place.texts.len() as u32 - 1)
            }
        });
    }
    Ok(selected)
}
