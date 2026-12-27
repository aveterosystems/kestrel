//! A changed copy of a symbol that nearly fits: with a pin more, such as that of the pad under the body, or with pins
//! on other pads. Everything else in it stays as it was, letter for letter.

use std::path::Path;

use ecad_kicad::{parse_symbols, write_library_symbol};
use ecad_model::*;
use serde::{Deserialize, Serialize};

use super::{
    Made, drawing, finished, name,
    pin::{Known, Pin, Side, by_unit, numbers, stack},
    sides::Sides,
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
    let mut taken: Vec<Point> = shown.iter().flat_map(|drawn| &drawn.pins).map(|pin| pin.at).collect();
    let drawn = &mut symbol.units[unit];
    for known in pins {
        let is_supply = matches!(known.kind, PinKind::PowerIn | PinKind::PowerOut);
        let same = |pin: &&mut PinDef| is_supply && pin.visible && *pin.name == *known.name && pin.kind == known.kind;
        if let Some(pin) = drawn.pins.iter_mut().find(same) {
            let mut all = numbers(&pin.number)?;
            all.extend(known.numbers);
            pin.number = stack(&all).into();
            continue;
        }
        let length = drawn.pins.first().map_or(STEP, |pin| pin.length);
        let side = known.side.unwrap_or_else(|| usual_side(&known));
        let (at, angle) = free(side, body, length, &taken).ok_or_else(|| {
            format!(
                "There's no room for pin {} on that side. Choose another, or make a new symbol.",
                known.number()
            )
        })?;
        taken.push(at);
        drawn.pins.push(drawing::pin(&known, at, angle, length));
    }
    Ok(())
}

/// Where a new symbol would have it.
fn usual_side(pin: &Known) -> Side {
    let sides = Sides::new(vec![pin.clone()]);
    match () {
        () if !sides.top.is_empty() => Side::Top,
        () if !sides.right.is_empty() => Side::Right,
        () if !sides.left.is_empty() => Side::Left,
        () => Side::Bottom,
    }
}

/// The free place on a side that is nearest to its middle, a step or more from every other pin.
fn free(side: Side, body: Rect, length: Nm, taken: &[Point]) -> Option<(Point, f64)> {
    let (least, most) = match side {
        Side::Top | Side::Bottom => (body.min.x, body.max.x),
        Side::Left | Side::Right => (body.min.y, body.max.y),
    };
    let middle = (least + most) / 2 / STEP * STEP;
    let steps = (0..=(most - least) / STEP).flat_map(|n| [middle + n * STEP, middle - n * STEP]);
    let on_edge = steps.filter(|along| *along > least && *along < most);
    let mut places = on_edge.map(|along| match side {
        Side::Top => (Point::new(along, body.min.y - length), 270.),
        Side::Bottom => (Point::new(along, body.max.y + length), 90.),
        Side::Left => (Point::new(body.min.x - length, along), 0.),
        Side::Right => (Point::new(body.max.x + length, along), 180.),
    });
    let near = |a: Point, b: Point| (a.x - b.x).abs() < STEP && (a.y - b.y).abs() < STEP;
    places.find(|(at, _)| !taken.iter().any(|other| near(*at, *other)))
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
