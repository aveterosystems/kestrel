//! Pins by their numbers or their names, of new parts and of those on the sheets.

use std::sync::Arc;

use ecad_arrange::{NewPart, Pin};
use ecad_model::{PinKind, Schematic};
use ecad_nets::stacked;
use ecad_text::plain;

use crate::{given::Given, names, words::listed};

/// The parts whose pins can be meant.
pub(super) struct Pins<'a> {
    schematic: &'a Schematic,
    new: &'a [NewPart],
}

/// The number of a pin, its name and what it does.
type Known = (Arc<str>, Arc<str>, PinKind);

impl<'a> Pins<'a> {
    pub fn new(schematic: &'a Schematic, new: &'a [NewPart]) -> Self {
        Self { schematic, new }
    }

    /// A list of pins that was given by a name.
    pub fn all(&self, given: &Given, key: &str) -> Result<Vec<Pin>, String> {
        let mut all = Vec::new();
        for pin in given.names(key)? {
            all.extend(self.of(pin)?);
        }
        Ok(all)
    }

    /// The pins that are to get a no-connect mark, and those that need none, as their symbols say that they never join
    /// anything.
    pub fn unused(&self, given: &Given) -> Result<(Vec<Pin>, Vec<Pin>), String> {
        let joins = |pin: &Pin| {
            let known = self.of_part(&pin.part).map_or(vec![], |(_, known)| known);
            !known
                .iter()
                .any(|(number, _, kind)| *number == pin.number && *kind == PinKind::NoConnect)
        };
        let mut pins = self.all(given, "unused")?;
        pins.sort();
        pins.dedup();
        Ok(pins.into_iter().partition(joins))
    }

    /// The pins that are meant by `U1.4` or `U1.VIN`. Several can have one name.
    pub fn of(&self, text: &str) -> Result<Vec<Pin>, String> {
        let (part, pin) = text
            .split_once('.')
            .ok_or_else(|| format!("{text} is no pin. Write its part and its number or name, such as U1.4."))?;
        let (reference, known) = self.of_part(part)?;
        let is_number =
            |number: &str| *number == *pin || stacked(number).is_some_and(|all| all.iter().any(|one| one == pin));
        let mut found: Vec<&Known> = known.iter().filter(|(number, ..)| is_number(number)).collect();
        if found.is_empty() {
            found = known.iter().filter(|(_, name, _)| is_called(name, pin)).collect();
        }
        if found.is_empty() {
            let mut all: Vec<&Known> = known.iter().collect();
            all.sort_by(|a, b| names::by_name(&a.0, &b.0));
            let all = all.iter().map(|(number, name, _)| match &**name {
                "" | "~" => number.to_string(),
                name => format!("{number} {}", plain(name)),
            });
            return Err(format!("{part} has no pin {pin}. It has {}.", listed(all, 40)));
        }
        let pin = |(number, ..): &Known| Pin {
            part: reference.clone(),
            number: number.clone(),
        };
        let mut pins: Vec<Pin> = found.into_iter().map(pin).collect();
        pins.sort();
        pins.dedup();
        Ok(pins)
    }

    /// What a part is called in the request, and its pins.
    fn of_part(&self, name: &str) -> Result<(Arc<str>, Vec<Known>), String> {
        let is_it = |part: &&NewPart| *part.reference == *name || part.reference.strip_prefix("#FLG?") == Some(name);
        if let Some(part) = self.new.iter().find(is_it) {
            let pins = part.def.units.iter().flat_map(|unit| &unit.pins);
            let pins = pins
                .map(|pin| (pin.number.clone(), pin.name.clone(), pin.kind))
                .collect();
            return Ok((part.reference.clone(), pins));
        }
        let symbols = names::symbols(self.schematic, name)?;
        let of = |symbol: &ecad_edit::schematic::SheetItem| {
            let ecad_nets::Item::Symbol(at) = symbol.item else {
                return None;
            };
            let sheet = self.schematic.sheets.get(symbol.sheet as usize)?;
            sheet.library.get(sheet.symbols.get(at as usize)?.def?)
        };
        // Every symbol of a part knows the pins of all its units.
        let def = symbols
            .iter()
            .find_map(of)
            .ok_or_else(|| format!("{name} has no symbol to read its pins from."))?;
        let pins = def.units.iter().flat_map(|unit| &unit.pins);
        Ok((
            name.into(),
            pins.map(|pin| (pin.number.clone(), pin.name.clone(), pin.kind))
                .collect(),
        ))
    }
}

/// By the name in the symbol, or as it is read there: `VDD` for `V_{DD}`.
fn is_called(name: &str, asked: &str) -> bool {
    name.eq_ignore_ascii_case(asked) || plain(name).eq_ignore_ascii_case(asked)
}

#[test]
fn a_pin_is_called_what_is_read_in_its_symbol() {
    assert!(is_called("V_{DD}", "VDD") && is_called("V_{DD}", "V_{DD}") && is_called("~{RESET}", "reset"));
    assert!(!is_called("V_{DD}", "VDDA"));
}
