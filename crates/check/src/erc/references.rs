//! Parts without a number or with the same one.
//!
//! Ported from KiCad: SCH_REFERENCE_LIST::CheckAnnotation of eeschema/sch_reference_list.cpp, which
//! KiCad runs before the other checks and not from its command line.
//! Copyright (C) 1992-2011 jean-pierre Charras <jp.charras at wanadoo.fr>
//! Copyright (C) 1992-2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::BTreeMap;

use ecad_nets::Item;

use super::checker::{Checker, shown_property};
use super::units::units_of;
use super::{Kind, Spot};

/// One use of a symbol.
struct Part {
    spot: Spot,
    unit: u32,
    /// How many units the symbol has.
    units: u32,
    value: String,
}

pub(super) fn check(c: &mut Checker) {
    let mut parts: BTreeMap<String, Vec<Part>> = BTreeMap::new();
    let mut unnumbered = vec![];
    for (instance, page) in c.pages.iter().enumerate() {
        for (i, symbol) in page.sheet().symbols.iter().enumerate() {
            let reference = page.reference(symbol);
            // Power symbols and flags get their numbers by themselves.
            if reference.starts_with('#') {
                continue;
            }
            let spot = (instance as u32, Item::Symbol(i as u32));
            if !reference.ends_with(|c: char| c.is_ascii_digit()) {
                unnumbered.push((spot, reference.to_owned()));
                continue;
            }
            let part = Part {
                spot,
                unit: page.unit(symbol),
                units: units_of(page.sheet(), symbol),
                value: shown_property(page, i, "Value"),
            };
            parts.entry(reference.to_owned()).or_default().push(part);
        }
    }
    for (spot, reference) in unnumbered {
        c.report(Kind::Unannotated, vec![spot], format!("{reference} isn't numbered."));
    }
    for (reference, mut parts) in parts {
        parts.sort_by_key(|p| p.unit);
        for part in parts.iter().filter(|p| p.unit > p.units) {
            let text = format!(
                "{reference} uses unit {}, but the symbol only has {}.",
                part.unit, part.units
            );
            c.report(Kind::ExtraUnits, vec![part.spot], text);
        }
        for pair in parts.windows(2) {
            check_pair(c, &reference, &pair[0], &pair[1]);
        }
    }
}

fn check_pair(c: &mut Checker, reference: &str, a: &Part, b: &Part) {
    let spots = vec![a.spot, b.spot];
    if a.unit == b.unit {
        let name = c.name(a.spot);
        c.report(
            Kind::DuplicateReference,
            spots,
            format!("Two parts use reference {name}."),
        );
    } else if a.units != b.units {
        let text = format!(
            "Two different parts use reference {reference}: one has {} units, the other {}.",
            a.units, b.units
        );
        c.report(Kind::DuplicateReference, spots, text);
    } else if a.value != b.value {
        let text = format!(
            "Units of {reference} have different values: {} and {}.",
            a.value, b.value
        );
        c.report(Kind::UnitValueMismatch, spots, text);
    }
}
