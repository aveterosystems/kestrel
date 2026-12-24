//! Values, footprints, fields and flags that differ.
//!
//! Ported from KiCad: pcbnew/drc/drc_test_provider_schematic_parity.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::Footprint;

use super::{Change, Mark, Part};
use crate::erc::fits_filters;

pub(super) fn check(part: &Part, footprint: &Footprint, changes: &mut Vec<Change>) {
    if footprint.value() != part.value {
        changes.push(Change::SetValue(part.value.clone()));
    }
    if *footprint.library != *part.footprint {
        changes.push(Change::Replace(part.footprint.clone()));
    }
    if !fits_filters(part.filters.iter().map(|f| &**f), &footprint.library) {
        changes.push(Change::OddFootprint(part.filters.clone()));
    }
    let flags = footprint.flags;
    for (mark, wanted, own) in [
        (Mark::DoNotFit, part.do_not_fit, flags.do_not_fit),
        (Mark::NotInBom, part.not_in_bom, flags.not_in_bom),
        (Mark::NotInPositions, part.not_in_positions, flags.not_in_positions),
    ] {
        if wanted != own {
            changes.push(Change::SetMark(mark, wanted));
        }
    }
    check_fields(part, footprint, changes);
}

fn check_fields(part: &Part, footprint: &Footprint, changes: &mut Vec<Change>) {
    // There are two ways to write that there is no data sheet.
    let sheet = |text: &str| if text == "~" { String::new() } else { text.to_owned() };
    for (name, value) in &part.fields {
        let own = footprint.property(name);
        let same = match &**name {
            // Every footprint has these two, and files leave them out when they are empty.
            "Datasheet" => sheet(own.unwrap_or("")) == sheet(value),
            // KiCad drops blanks round a description on its way to the board.
            "Description" => own.unwrap_or("").trim() == value.trim(),
            _ => own == Some(value),
        };
        if !same {
            changes.push(Change::SetField {
                name: name.clone(),
                value: value.clone(),
            });
        }
    }
}
