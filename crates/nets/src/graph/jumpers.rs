//! Pins that parts join inside themselves.
//!
//! Ported from KiCad: updateSymbolConnectivity of eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::sync::Arc;

use ecad_model::PinDef;

use crate::page::Page;
use crate::symbol::{pins, stacked};

/// The pairs of pins that are joined. `first_pin` gives the place of the first pin of a symbol, which
/// its others follow.
pub(super) fn joined(page: Page, first_pin: impl Fn(u32) -> Option<usize>) -> Vec<(usize, usize)> {
    let mut joined = vec![];
    for (i, symbol) in page.sheet().symbols.iter().enumerate() {
        let Some(def) = symbol.def.and_then(|d| page.sheet().library.get(d)) else {
            continue;
        };
        if !def.same_numbers_join && def.joined_pins.is_empty() {
            continue;
        }
        let Some(first) = first_pin(i as u32) else { continue };
        let pins: Vec<&PinDef> = pins(page.sheet(), symbol, page.unit(symbol)).collect();
        for (n, pin) in pins.iter().enumerate().filter(|_| def.same_numbers_join) {
            let twin = pins[..n].iter().position(|o| o.number == pin.number);
            joined.extend(twin.map(|t| (first + t, first + n)));
        }
        for group in &def.joined_pins {
            let place = |number: &Arc<str>| {
                let stacked = |p: &&PinDef| stacked(&p.number).is_some_and(|all| all.iter().any(|a| **a == **number));
                let own = pins.iter().position(|p| p.number == *number);
                own.or_else(|| pins.iter().position(stacked))
            };
            let places: Vec<usize> = group.iter().filter_map(place).collect();
            joined.extend(places.windows(2).map(|w| (first + w[0], first + w[1])));
        }
    }
    joined
}
