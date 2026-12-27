//! A changed copy of a symbol that nearly fits: with a pin more, such as that of the pad under the body, or with pins
//! on other pads. Everything else in it stays as it was, letter for letter.

use std::path::Path;

use ecad_kicad::{parse_symbols, write_library_symbol};
use ecad_model::*;
use serde::{Deserialize, Serialize};

use super::{
    Made, drawing, finished, name,
    pin::{Known, Pin, by_unit, numbers, stack},
    room::Room,
};

const STEP: Nm = 2_540_000;

/// What the copy has that the symbol hasn't.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    /// Of the copy.
    pub name: String,
    /// Library and name of the footprint it has. Empty for that of the symbol.
    pub footprint: String,
    /// Pins that are missing. One more of a supply goes onto the pin that is there.
    pub add: Vec<Pin>,
    /// Pins that are on other pads.
    pub numbers: Vec<Renumbered>,
}

/// A pin that gets another number.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Renumbered {
    /// As the symbol has it.
    pub from: String,
    /// As the footprint has it: one pad or several, such as `3, 9`.
    pub to: String,
}

/// Makes the copy of a symbol that was read with its text.
pub fn changed(from: &SymbolDef, change: &Change) -> Result<Made, String> {
    let failed = |error: ecad_kicad::Error| format!("Couldn't copy the symbol: {error}");
    let written = from.written.as_ref().ok_or("The text of the symbol is missing.")?;
    let library = format!(
        "(kicad_symbol_lib\n\t(version {})\n\t(generator \"kicad_symbol_editor\")\n\t(generator_version \"10.0\")\n\t{}\n)\n",
        written.version, written.text
    );
    let read = parse_symbols(library.clone().into_bytes(), Path::new("copy.kicad_sym")).map_err(failed)?;
    let mut symbol = read.symbols.first().cloned().ok_or("The symbol is empty.")?;
    let old = symbol
        .id
        .split_once(':')
        .map_or(&*symbol.id, |(_, name)| name)
        .to_owned();
    let new = name(&change.name)?;
    symbol.id = format!(":{new}").into();
    for property in &mut symbol.properties {
        match &*property.name {
            "Value" => property.text.text = new.into(),
            "Footprint" if !change.footprint.trim().is_empty() => property.text.text = change.footprint.trim().into(),
            _ => {}
        }
    }
    let mut notes = vec![];
    renumber(&mut symbol, &change.numbers)?;
    if !change.add.is_empty() {
        for (unit, pins) in added(&symbol, &change.add, &mut notes)? {
            add(&mut symbol, unit, pins)?;
        }
    }
    check_numbers(&symbol)?;
    finished(
        write_library_symbol(&library, Some(&old), &symbol, None).map_err(failed)?,
        notes,
    )
}

/// All at once, so that two pins can change places.
fn renumber(symbol: &mut SymbolDef, numbers_of: &[Renumbered]) -> Result<(), String> {
    let mut found = vec![false; numbers_of.len()];
    for unit in &mut symbol.units {
        for pin in &mut unit.pins {
            let Some(n) = numbers_of.iter().position(|change| change.from.trim() == &*pin.number) else {
                continue;
            };
            found[n] = true;
            pin.number = stack(&numbers(&numbers_of[n].to)?).into();
        }
    }
    match found.iter().position(|found| !found) {
        Some(n) => Err(format!("The symbol has no pin {}.", numbers_of[n].from)),
        None => Ok(()),
    }
}

/// The pins to add by the place of the drawing they go into. Units are given by their letter or number, and one
/// without goes to the drawing with the ground pins.
fn added(symbol: &SymbolDef, pins: &[Pin], notes: &mut Vec<String>) -> Result<Vec<(usize, Vec<Known>)>, String> {
    let mut all: Vec<(usize, Vec<Known>)> = vec![];
    for pin in pins {
        let unit = pin.unit.trim().to_uppercase();
        let is_it = |drawn: &UnitDef| unit == drawn.unit.to_string() || unit == ecad_nets::unit_letters(drawn.unit);
        let place = match unit.is_empty() {
            true => symbol
                .units
                .iter()
                .position(|drawn| drawn.pins.iter().any(|pin| super::kind::is_ground(&pin.name)))
                .or_else(|| symbol.units.iter().position(|drawn| !drawn.pins.is_empty())),
            false => symbol.units.iter().position(is_it),
        };
        let place = place.ok_or_else(|| format!("The symbol has no unit {}.", pin.unit))?;
        let known = by_unit(std::slice::from_ref(pin), notes)?.remove(0);
        match all.iter_mut().find(|(other, _)| *other == place) {
            Some((_, pins)) => pins.extend(known),
            None => all.push((place, known)),
        }
    }
    Ok(all)
}

fn add(symbol: &mut SymbolDef, unit: usize, pins: Vec<Known>) -> Result<(), String> {
    // Drawings that are shared by all units are the body of this one too.
    let shown = symbol
        .units
        .iter()
        .filter(|drawn| drawn.unit == symbol.units[unit].unit || drawn.unit == 0);
    let shown: Vec<UnitDef> = shown.cloned().collect();
    let body = shown.iter().filter_map(drawing::body).reduce(Rect::union);
    let body = body.ok_or("The symbol has no body to add a pin to. Make a new one.")?;
    let mut all: Vec<PinDef> = shown.into_iter().flat_map(|drawn| drawn.pins).collect();
    let offset = symbol.show_pin_names.then_some(symbol.pin_name_offset);
    let drawn = &mut symbol.units[unit];
    for known in pins {
        let is_supply = matches!(known.kind, PinKind::PowerIn | PinKind::PowerOut);
        let same = |pin: &&mut PinDef| is_supply && pin.visible && *pin.name == *known.name && pin.kind == known.kind;
        if let Some(pin) = drawn.pins.iter_mut().find(same) {
            let mut joined = numbers(&pin.number)?;
            joined.extend(known.numbers);
            pin.number = stack(&joined).into();
            continue;
        }
        let length = drawn.pins.first().map_or(STEP, |pin| pin.length);
        let pin = Room {
            body,
            all: &all,
            offset,
        }
        .place(&known, length)
        .ok_or_else(|| {
            format!(
                "There's no room for pin {} on that side. Choose another, or make a new symbol.",
                known.number()
            )
        })?;
        all.push(pin.clone());
        drawn.pins.push(pin);
    }
    Ok(())
}

/// A pad can be on one pin only.
fn check_numbers(symbol: &SymbolDef) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    // The alternate body has the same pins again.
    let pins = symbol
        .units
        .iter()
        .filter(|unit| unit.body < 2)
        .flat_map(|unit| &unit.pins);
    for pin in pins {
        for number in ecad_nets::stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]) {
            if !seen.insert(number.clone()) && !symbol.same_numbers_join {
                return Err(format!("Pin {number} would be there twice."));
            }
        }
    }
    Ok(())
}
