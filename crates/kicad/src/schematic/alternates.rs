//! The functions chosen for pins that have several.
//!
//! A symbol whose pins do something else than the library says gets a definition of its own, so
//! that everyone who asks for its pins gets the ones that count.

use std::sync::Arc;

use ecad_model::*;

use super::pins::{pin_kind, pin_shape};
use super::reader::with_slashes;
use crate::values::{first_text, raw_arg};
use crate::{Node, Tree};

/// Gives the symbols of a sheet the pins chosen for them.
pub(super) fn apply(tree: &Tree, sheet: &mut Sheet) {
    let mut own: Vec<(usize, Arc<SymbolDef>)> = vec![];
    for (n, symbol) in sheet.symbols.iter().enumerate() {
        let (Some(node), Some(def)) = (symbol.src.and_then(|id| tree.node(id)), symbol.def) else {
            continue;
        };
        let chosen: Vec<_> = node.all("pin").filter_map(chosen).collect();
        if chosen.is_empty() {
            continue;
        }
        let library = tree.root().get("lib_symbols");
        let mut known = library.into_iter().flat_map(|l| l.all("symbol"));
        let known = known.find(|k| with_slashes(&first_text(*k)) == sheet.library[def].id);
        if let Some(changed) = known.and_then(|k| with_functions(&sheet.library[def], k, &chosen)) {
            let plain = Some(def);
            own.push((n, Arc::new(SymbolDef { plain, ..changed })));
        }
    }
    if own.is_empty() {
        return;
    }
    let library = Arc::make_mut(&mut sheet.library);
    let symbols = Arc::make_mut(&mut sheet.symbols);
    for (symbol, def) in own {
        // Symbols with the same choices share a definition.
        let same = library.iter().position(|d| *d == def);
        symbols[symbol].def = Some(same.unwrap_or(library.len()));
        if same.is_none() {
            library.push(def);
        }
    }
}

/// The number of a pin and the function chosen for it.
fn chosen(pin: Node) -> Option<(Arc<str>, Arc<str>)> {
    Some((first_text(pin), first_text(pin.get("alternate")?)))
}

/// The definition with other pins, or `None` when the library does not offer those functions.
fn with_functions(def: &SymbolDef, library: Node, chosen: &[(Arc<str>, Arc<str>)]) -> Option<SymbolDef> {
    let mut out = def.clone();
    let mut found = false;
    let units = library.all("symbol").chain([library]);
    for pin in units.flat_map(|u| u.all("pin")) {
        let number = pin.get("number").map(first_text).unwrap_or_default();
        let Some((_, function)) = chosen.iter().find(|(n, _)| *n == number) else {
            continue;
        };
        let Some(function) = pin.all("alternate").find(|a| first_text(*a) == *function) else {
            continue;
        };
        for p in out.units.iter_mut().flat_map(|u| &mut u.pins) {
            if p.number == number {
                p.name = first_text(function);
                p.kind = pin_kind(raw_arg(function, 1)).unwrap_or(p.kind);
                p.shape = pin_shape(raw_arg(function, 2)).unwrap_or(p.shape);
                found = true;
            }
        }
    }
    found.then_some(out)
}
