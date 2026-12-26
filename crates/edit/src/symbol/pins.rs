//! Rows of pins, and the numbers and names they count on with.

use std::sync::Arc;

use ecad_model::*;

use super::Item;
use super::command::{New, add, check};
use crate::Error;

/// The most pins one row makes, which is more than any part has.
const MOST: u32 = 1000;

/// `count` pins in a row from a pin, which is the first and is selected with the rest.
pub(super) fn row(s: &mut SymbolDef, pin: Item, count: u32, step: Point, numbers: i64) -> Result<Vec<Item>, Error> {
    check(s, &[pin])?;
    let Item::Pin(u, k) = pin else {
        return Err(Error::Unfit("Choose a pin to repeat."));
    };
    if count == 0 || count > MOST {
        return Err(Error::Unfit("A row has from 1 to 1,000 pins."));
    }
    if count > 1 && step == Point::ZERO {
        return Err(Error::Unfit("Pins in a row need a step between them."));
    }
    if count > 1 && numbers == 0 {
        return Err(Error::Unfit("Each pin of a row needs a number of its own."));
    }
    let unit = &s.units[u as usize];
    let first = unit.pins[k as usize].clone();
    let mut new = vec![];
    for n in 1..i64::from(count) {
        let number = counted(&first.number, numbers * n).ok_or(Error::Unfit("The numbers would go below zero."))?;
        new.push(New::Pin(PinDef {
            at: first.at + Point::new(step.x * n, step.y * n),
            name: counted(&first.name, n).unwrap_or_else(|| first.name.clone()),
            number,
            ..first.clone()
        }));
    }
    let (unit, body) = (unit.unit, unit.body);
    let mut selected = vec![pin];
    selected.extend(add(s, unit, body, new)?);
    Ok(selected)
}

/// A number or name counted on by `by`, by the digits it ends in, keeping the width of those with a leading zero:
/// `A9` becomes `A10`, `07` becomes `08` and `D0` becomes `D1`. `None` for a text that does not end in digits, or that would go below zero.
pub fn counted(text: &str, by: i64) -> Option<Arc<str>> {
    let digits = text.len() - text.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (stem, count) = text.split_at(text.len() - digits);
    let next = count.parse::<i64>().ok()?.checked_add(by)?;
    let width = if count.len() > 1 && count.starts_with('0') {
        digits
    } else {
        0
    };
    (next >= 0).then(|| format!("{stem}{next:0width$}").into())
}

/// The number after the highest plain number of the symbol's pins, or 1.
pub fn next_free_number(s: &SymbolDef) -> Arc<str> {
    let highest = s
        .units
        .iter()
        .flat_map(|u| &u.pins)
        .filter_map(|p| p.number.parse::<u64>().ok())
        .max();
    highest.map_or(1, |n| n + 1).to_string().into()
}
