//! A symbol made from the list of pins in a datasheet, or from another symbol that nearly fits.
//!
//! How it is drawn follows KiCad's library convention (KLC):
//!
//! - S3.1 to S3.3 and S3.6: the origin in the middle, texts of 50 mil, a filled body with a line of 10 mil, and pin
//!   names 20 mil from the edge
//! - S4.1: pins on a grid of 100 mil, as long as their numbers need
//! - S4.2: pins together that work together, inputs left and outputs right, supplies up and ground down. The input of
//!   a regulator is at the left, across from its output
//! - S4.3: pins of one supply stacked as one pin with several numbers, as KiCad 10 has them. Pins that join nothing
//!   are never stacked
//! - S4.6: pins that join nothing are hidden on the edge of the body, and no others are hidden
//!
//! The files:
//!
//! - `pin`: what is known of a pin, and the numbers it can have
//! - `kind`: the words of datasheets for what a pin does, and what its name says of that
//! - `table`: pins from a table that was copied out of a datasheet or a spreadsheet
//! - `sides`: which pin goes to which side, in which order
//! - `drawing`: where that puts them, and the body round them
//! - `copy`: a changed copy of a symbol, with a pin more or other numbers
//! - `room`: where that pin goes, so that its name can be read

mod copy;
mod drawing;
mod kind;
mod pin;
mod room;
mod sides;
mod table;
#[cfg(test)]
mod tests;

use std::path::Path;

use ecad_edit::symbol::{LOCKED, new_symbol};
use ecad_kicad::{new_symbol_library, parse_symbols, write_library_symbol};
use ecad_model::{HAlign, Point, SchProperty, SymbolDef, UnitDef, mm};
use serde::{Deserialize, Serialize};

pub use copy::{Change, Renumbered, changed};
pub use kind::kind_name;
pub use pin::{Pin, Side};
pub use table::from_table;

/// What is known of a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Part {
    /// Of the symbol, which is its value too.
    pub name: String,
    /// The letters before the number of the part. Empty for `U`.
    pub reference: String,
    pub description: String,
    pub keywords: String,
    /// Its address.
    pub datasheet: String,
    /// Library and name of the footprint it usually has.
    pub footprint: String,
    pub pins: Vec<Pin>,
}

/// A symbol that was made.
#[derive(Clone, Debug)]
pub struct Made {
    /// With its text, as a sheet takes it in. Its library is empty.
    pub symbol: SymbolDef,
    /// A library with just this symbol, as KiCad would write it.
    pub text: String,
    /// What had to be guessed, one line for each.
    pub notes: Vec<String>,
}

/// Makes the symbol of a part. An error says what is missing, or what can't be right.
pub fn make(part: &Part) -> Result<Made, String> {
    let mut notes = vec![];
    let units = pin::by_unit(&part.pins, &mut notes)?;
    let mut symbol = new_symbol(&format!(":{}", name(&part.name)?));
    let sides: Vec<_> = units.into_iter().map(sides::Sides::new).collect();
    symbol.units = sides
        .iter()
        .zip(1..)
        .map(|(sides, unit)| drawing::unit(sides, unit))
        .collect();
    fill_in(&mut symbol, part);
    place_fields(&mut symbol);
    if !alike(&symbol.units) {
        symbol.properties.push(field(&symbol, LOCKED, ""));
    }
    let text = write_library_symbol(&new_symbol_library(), None, &symbol, None);
    finished(
        text.map_err(|error| format!("Couldn't write the symbol: {error}"))?,
        notes,
    )
}

/// Reads what was written, so that what is shown is what the file holds.
fn finished(text: String, notes: Vec<String>) -> Result<Made, String> {
    let read = parse_symbols(text.clone().into_bytes(), Path::new("made.kicad_sym"));
    let symbol = read.and_then(|read| read.with_text(0));
    Ok(Made {
        symbol: symbol.map_err(|error| format!("Couldn't read the symbol again: {error}"))?,
        text,
        notes,
    })
}

fn name(name: &str) -> Result<&str, String> {
    match name.trim() {
        "" => Err("The symbol has no name.".into()),
        name if name.contains([':', '/', '\\', '"']) => Err("A symbol name can't contain : / \\ or \".".into()),
        name => Ok(name),
    }
}

fn fill_in(symbol: &mut SymbolDef, part: &Part) {
    for property in &mut symbol.properties {
        let text = match &*property.name {
            "Reference" if !part.reference.trim().is_empty() => &part.reference,
            "Footprint" => &part.footprint,
            "Datasheet" => &part.datasheet,
            "Description" => &part.description,
            _ => continue,
        };
        property.text.text = text.trim().into();
    }
    if !part.keywords.trim().is_empty() {
        symbol
            .properties
            .push(field(symbol, "ki_keywords", part.keywords.trim()));
    }
    // KLC S5.2: any footprint like it will do, such as one with thermal vias.
    if let Some((_, footprint)) = part.footprint.trim().split_once(':') {
        symbol
            .properties
            .push(field(symbol, "ki_fp_filters", &format!("{footprint}*")));
    }
}

/// A hidden field, like those that every symbol has.
fn field(symbol: &SymbolDef, name: &str, text: &str) -> SchProperty {
    let mut field = symbol.properties[symbol.properties.len() - 1].clone();
    (field.name, field.text.text, field.text.visible) = (name.into(), text.into(), false);
    field
}

/// Reference and value above the body at the left, one over the other, or beside the pins that are there.
fn place_fields(symbol: &mut SymbolDef) {
    let bodies: Vec<_> = symbol.units.iter().filter_map(drawing::body).collect();
    let left = bodies.iter().map(|body| body.min.x).min().unwrap_or(0);
    let top = bodies.iter().map(|body| body.min.y).min().unwrap_or(0);
    let pins = symbol.units.iter().flat_map(|unit| &unit.pins);
    let above = pins.filter(|pin| pin.angle == 270.).map(|pin| pin.at.x).max();
    let line = mm(1.27);
    for property in &mut symbol.properties {
        let at = match (&*property.name, above) {
            ("Reference", None) => Point::new(left, top - 3 * line),
            ("Reference", Some(_)) => Point::new(left, top - line),
            ("Value", None) => Point::new(left, top - line),
            ("Value", Some(last)) => Point::new(last + line, top - line),
            _ => continue,
        };
        property.text.at = at;
        property.text.style.h = HAlign::Left;
    }
}

/// Whether any unit can stand for another, as those of a part with several of the same can.
fn alike(units: &[UnitDef]) -> bool {
    let of = |unit: &UnitDef| -> Vec<_> { unit.pins.iter().map(|pin| (pin.at, pin.kind)).collect() };
    units.windows(2).all(|pair| of(&pair[0]) == of(&pair[1]))
}
