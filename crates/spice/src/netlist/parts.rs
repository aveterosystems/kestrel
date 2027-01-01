//! The parts that go into a netlist, each with its fields and the nets of its pins.
//!
//! Ported from KiCad: eeschema/netlist_exporters/netlist_exporter_base.cpp, findNextSymbol and
//! CreatePinList, and netlist_exporter_spice.cpp, collectMergedSimPins.
//! Copyright (C) 1992-2013 jp.charras at wanadoo.fr
//! Copyright (C) 2013 SoftPLC Corporation, Dick Hollenbeck <dick@softplc.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::cmp::Ordering;
use std::collections::HashSet;

use ecad_model::{Schematic, Symbol, SymbolDef};
use ecad_nets::{Item, Nets, Owner, Page, pins, property};

use crate::fields::{self, Fields};
use crate::model::Libraries;

/// One part of the circuit.
pub(crate) struct Part {
    /// The use of the sheet and the place on it of the symbol whose fields count.
    pub instance: u32,
    pub symbol: u32,
    pub fields: Fields,
    /// The numbers of its pins in natural order, of all its units, with their nets as KiCad names them.
    pub pins: Vec<(String, String)>,
    /// The numbers of the pins its library symbol has, in natural order.
    pub library_pins: Vec<String>,
}

/// Every part that takes part in simulation, sheet by sheet. Parts of several units are one.
/// `libraries` find the models that the fields of KiCad 6 name.
pub(crate) fn parts(schematic: &Schematic, nets: &Nets, libraries: &mut Libraries) -> Vec<Part> {
    let mut found = vec![];
    let mut seen = HashSet::new();
    for instance in 0..schematic.instances.len() {
        let Some(page) = Page::new(schematic, instance) else {
            continue;
        };
        for (index, symbol) in page.sheet().symbols.iter().enumerate() {
            let Some(def) = symbol.def.and_then(|d| page.sheet().library.get(d)) else {
                continue;
            };
            let reference = page.reference(symbol);
            if reference.starts_with('#') || !symbol.in_simulation {
                continue;
            }
            let several = units(def) > 1;
            if several && !seen.insert(reference.to_owned()) {
                continue;
            }
            found.push(part(schematic, nets, page, index, several, libraries));
        }
    }
    found
}

fn part(
    schematic: &Schematic,
    nets: &Nets,
    page: Page,
    index: usize,
    several: bool,
    libraries: &mut Libraries,
) -> Part {
    let symbol = &page.sheet().symbols[index];
    let reference = page.reference(symbol).to_owned();
    let mut uses = vec![(page, index)];
    if several {
        uses.extend(other_units(schematic, &reference, page.instance, index));
    }
    let shown = |text: &str| page.shown(Owner::Symbol(index), text).into_owned();
    let mut named = fields::Named(
        symbol
            .properties
            .iter()
            .map(|p| (p.name.to_string(), shown(&p.text.text)))
            .collect(),
    );
    if several && let Some(merged) = Some(merged_pins(&uses)).filter(|p| !p.is_empty()) {
        named.0.retain(|f| f.0 != fields::PINS);
        named.0.push((fields::PINS.to_owned(), merged));
    }
    let mut unit_pins: Vec<String> = pins(page.sheet(), symbol, page.unit(symbol))
        .map(|p| p.number.to_string())
        .collect();
    unit_pins.sort_by(|a, b| natural(a, b));
    // shortcut: a KiCad 6 part of several units is migrated from the fields of this unit, where KiCad
    // migrates each and merges their pins; do the same once such a part simulates differently.
    fields::migrate(&mut named, &reference, &unit_pins, libraries);
    unit_pins.sort();
    Part {
        instance: page.instance as u32,
        symbol: index as u32,
        fields: Fields::read(&reference, |name| named.get(name), &unit_pins),
        pins: pin_nets(nets, &uses),
        library_pins: library_pins(page, symbol),
    }
}

/// The other symbols of the same reference, on every use of every sheet.
fn other_units<'a>(schematic: &'a Schematic, reference: &str, instance: usize, index: usize) -> Vec<(Page<'a>, usize)> {
    let mut found = vec![];
    for at in 0..schematic.instances.len() {
        let Some(page) = Page::new(schematic, at) else { continue };
        for (place, symbol) in page.sheet().symbols.iter().enumerate() {
            if (at, place) != (instance, index) && page.reference(symbol) == reference {
                found.push((page, place));
            }
        }
    }
    found
}

/// `Sim.Pins` of every unit together, the first of each pin number counting.
fn merged_pins(uses: &[(Page, usize)]) -> String {
    let mut numbers = HashSet::new();
    let mut merged = vec![];
    for (page, index) in uses {
        let symbol = &page.sheet().symbols[*index];
        let Some(text) = property(&symbol.properties, fields::PINS) else {
            continue;
        };
        let text = page.shown(Owner::Symbol(*index), text);
        for word in text.split_whitespace() {
            if let Some((number, _)) = word.split_once('=')
                && numbers.insert(number.to_owned())
            {
                merged.push(word.to_owned());
            }
        }
    }
    merged.join(" ")
}

/// The pins of all the units, by number in natural order, each with its net.
fn pin_nets(nets: &Nets, uses: &[(Page, usize)]) -> Vec<(String, String)> {
    let mut all = vec![];
    for (page, index) in uses {
        let symbol = &page.sheet().symbols[*index];
        for (place, pin) in pins(page.sheet(), symbol, page.unit(symbol)).enumerate() {
            let net = nets.net(page.instance, Item::Pin(*index as u32, place as u32));
            let name = net.map_or(String::new(), |n| nets.name(n).to_owned());
            let numbers = ecad_nets::stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
            all.extend(numbers.into_iter().map(|number| (number, name.clone())));
        }
    }
    all.sort_by(|a, b| natural(&a.0, &b.0));
    all.dedup_by(|a, b| a.0 == b.0);
    all
}

fn library_pins(page: Page, symbol: &Symbol) -> Vec<String> {
    let def = symbol.def.and_then(|d| page.sheet().library.get(d));
    let units = def.map_or(&[][..], |d| &d.units);
    let mut numbers: Vec<String> = units
        .iter()
        .flat_map(|u| &u.pins)
        .map(|p| p.number.to_string())
        .collect();
    numbers.sort_by(|a, b| natural(a, b));
    numbers
}

fn units(def: &SymbolDef) -> u32 {
    def.units.iter().map(|u| u.unit).max().unwrap_or(1)
}

/// Compares as KiCad's StrNumCmp does, ignoring case: numbers in the text by their value, so
/// that `2` comes before `10`.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut value: u128 = 0;
                    while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                        value = value.saturating_mul(10).saturating_add(u128::from(d));
                        chars.next();
                    }
                    value
                };
                let order = take(&mut a).cmp(&take(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_ascii_uppercase().cmp(&y.to_ascii_uppercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_by_value() {
        let mut all = vec!["10", "2", "1", "A3", "a10", "a2"];
        all.sort_by(|a, b| natural(a, b));
        assert_eq!(all, ["1", "2", "10", "a2", "A3", "a10"]);
    }
}
