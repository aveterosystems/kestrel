//! Parts of several units that do not agree or are not all there.
//!
//! Ported from KiCad: ERC_TESTER::TestMultiunitFootprints and TestMissingUnits of
//! eeschema/erc/erc.cpp.
//! Copyright (C) 2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::*;
use ecad_nets::Item;

use super::checker::{Checker, shown_property};
use super::names::listed;
use super::{Kind, Spot};

/// How many units a symbol has, one at least.
pub(super) fn units_of(sheet: &Sheet, symbol: &Symbol) -> u32 {
    let def = symbol.def.and_then(|d| sheet.library.get(d));
    let units = def.into_iter().flat_map(|d| &d.units).map(|u| u.unit);
    units.max().unwrap_or(1).max(1)
}

/// One placed unit.
struct Unit<'a> {
    spot: Spot,
    unit: u32,
    footprint: String,
    definition: &'a SymbolDef,
}

pub(super) fn check(c: &mut Checker) {
    let mut parts: BTreeMap<String, Vec<Unit>> = BTreeMap::new();
    for (instance, page) in c.pages.iter().enumerate() {
        let sheet = page.sheet();
        for (i, symbol) in sheet.symbols.iter().enumerate() {
            let reference = page.reference(symbol);
            let Some(definition) = symbol.def.and_then(|d| sheet.library.get(d)) else {
                continue;
            };
            if units_of(sheet, symbol) > 1 && !reference.ends_with('?') {
                parts.entry(reference.to_owned()).or_default().push(Unit {
                    spot: (instance as u32, Item::Symbol(i as u32)),
                    unit: page.unit(symbol),
                    footprint: shown_property(page, i, "Footprint"),
                    definition,
                });
            }
        }
    }
    for (reference, units) in &parts {
        check_footprints(c, reference, units);
        check_missing(c, reference, units);
    }
}

fn check_footprints(c: &mut Checker, reference: &str, units: &[Unit]) {
    let mut set = units.iter().filter(|u| !u.footprint.is_empty());
    let Some(first) = set.next() else { return };
    for other in set.filter(|u| u.footprint != first.footprint) {
        let text = format!(
            "Units of {reference} have different footprints: {} and {}.",
            first.footprint, other.footprint
        );
        let at = c.at(other.spot);
        c.report_at(Kind::DifferentUnitFootprint, vec![first.spot, other.spot], at, text);
    }
}

fn check_missing(c: &mut Checker, reference: &str, units: &[Unit]) {
    let Some(first) = units.first() else { return };
    let all = first.definition.units.iter().map(|u| u.unit).max().unwrap_or(1);
    if units.len() == all as usize {
        return;
    }
    let placed: BTreeSet<u32> = units.iter().map(|u| u.unit).collect();
    let missing: Vec<u32> = (1..=all).filter(|u| !placed.contains(u)).collect();
    // Pins that every unit has count as well.
    let with = |kind: PinKind| {
        let has = |&u: &u32| {
            let drawings = first.definition.units.iter().filter(|d| [0, u].contains(&d.unit));
            drawings.flat_map(|d| &d.pins).any(|p| p.kind == kind)
        };
        missing.iter().copied().filter(has).collect::<Vec<u32>>()
    };
    let checks = [
        (Kind::MissingUnit, missing.clone(), ""),
        (Kind::MissingPowerPin, with(PinKind::PowerIn), " with power inputs"),
        (Kind::MissingInputPin, with(PinKind::Input), " with inputs"),
        (
            Kind::MissingBidiPin,
            with(PinKind::Bidirectional),
            " with bidirectional pins",
        ),
    ];
    for (kind, units, pins) in checks {
        if units.is_empty() {
            continue;
        }
        let names: Vec<String> = units.iter().map(u32::to_string).collect();
        let (many, are) = if units.len() == 1 {
            ("unit", "is")
        } else {
            ("units", "are")
        };
        let text = format!(
            "{reference} is not complete: {many} {}{pins} {are} not placed.",
            listed(&names)
        );
        c.report(kind, vec![first.spot], text);
    }
}
