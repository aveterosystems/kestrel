//! Adding and taking away units and the alternate body style, and which units are interchangeable.

use ecad_model::*;

use super::{Item, pins::next_free_number};
use crate::Error;

/// Whether a drawing is on show in the unit `unit` and body style `body`.
pub fn shows(drawn: &UnitDef, unit: u32, body: u32) -> bool {
    (drawn.unit == 0 || drawn.unit == unit) && (drawn.body == 0 || drawn.body == body)
}

/// How many units the symbol has: at least one.
pub fn unit_count(s: &SymbolDef) -> u32 {
    s.units.iter().map(|u| u.unit).max().unwrap_or(0).max(1)
}

/// The letters KiCad puts after a reference for a unit: A to Z, then AA, AB and on.
pub fn unit_letters(unit: u32) -> String {
    let mut n = unit.max(1);
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The field KiCad keeps, empty, in a symbol whose units are not interchangeable.
pub const LOCKED: &str = "ki_locked";

/// Whether any unit of the symbol can stand for another, as those of a quad op-amp can but not a relay's coil and its
/// contacts. KiCad says they cannot with an empty field called `ki_locked`.
pub fn is_interchangeable(s: &SymbolDef) -> bool {
    unit_count(s) > 1 && !s.properties.iter().any(|p| &*p.name == LOCKED)
}

/// A unit after the last. A copy keeps the drawing of the unit it copies, in every body style, and its pins are
/// numbered on from the highest number. Selects what it made.
pub(super) fn add(s: &mut SymbolDef, copy: Option<u32>) -> Result<Vec<Item>, Error> {
    let unit = unit_count(s) + 1;
    let Some(copy) = copy else {
        s.units.push(UnitDef {
            unit,
            body: 1,
            ..UnitDef::default()
        });
        return Ok(vec![]);
    };
    if copy == 0 || copy >= unit {
        return Err(Error::Unfit("That unit doesn't exist."));
    }
    let start = s.units.len();
    let copies: Vec<UnitDef> = s.units.iter().filter(|u| u.unit == copy).cloned().collect();
    let mut numbers: Vec<(std::sync::Arc<str>, std::sync::Arc<str>)> = vec![];
    let mut next = next_free_number(s).parse::<u64>().unwrap_or(1);
    for mut drawn in copies {
        drawn.unit = unit;
        drawn.shapes.iter_mut().for_each(|shape| shape.src = None);
        drawn.texts.iter_mut().for_each(|text| text.src = None);
        for pin in &mut drawn.pins {
            // A pin of the alternate body style is the same pin, so it keeps the number given in the usual one.
            let given = numbers
                .iter()
                .find(|(old, _)| *old == pin.number)
                .map(|(_, new)| new.clone());
            let new = given.unwrap_or_else(|| {
                next += 1;
                (next - 1).to_string().into()
            });
            numbers.push((pin.number.clone(), new.clone()));
            pin.number = new;
        }
        s.units.push(drawn);
    }
    let made = s.units.iter().enumerate().skip(start);
    Ok(made
        .flat_map(|(n, u)| (0..u.pins.len() as u32).map(move |k| Item::Pin(n as u32, k)))
        .collect())
}

/// Takes a unit away. The last one stays, as a symbol has at least one.
pub(super) fn remove(s: &mut SymbolDef, unit: u32) -> Result<(), Error> {
    if unit == 0 || unit > unit_count(s) {
        return Err(Error::Unfit("That unit doesn't exist."));
    }
    if unit_count(s) == 1 {
        return Err(Error::Unfit("A symbol needs at least one unit."));
    }
    s.units.retain(|u| u.unit != unit);
    s.units.iter_mut().filter(|u| u.unit > unit).for_each(|u| u.unit -= 1);
    Ok(())
}

/// Gives every unit an alternate body style, a copy of its usual one, or takes those away.
pub(super) fn body_styles(s: &mut SymbolDef, on: bool) -> Result<(), Error> {
    let has = s.units.iter().any(|u| u.body == 2);
    if on == has {
        return Ok(());
    }
    if !on {
        s.units.retain(|u| u.body != 2);
        return Ok(());
    }
    if s.power {
        return Err(Error::Unfit("Power symbols can't have an alternate body."));
    }
    let usual: Vec<UnitDef> = s.units.iter().filter(|u| u.body == 1).cloned().collect();
    for mut drawn in usual {
        drawn.body = 2;
        drawn.shapes.iter_mut().for_each(|shape| shape.src = None);
        drawn.texts.iter_mut().for_each(|text| text.src = None);
        s.units.push(drawn);
    }
    Ok(())
}
