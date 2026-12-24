//! The functions chosen for pins that have several.
//!
//! A symbol whose pins do something else than the library says gets a definition of its own, so
//! that everyone who asks for its pins gets the ones that count.

use std::sync::Arc;

use ecad_model::*;

use crate::values::first_text;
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
        if let Some(changed) = sheet.library[def].with_functions(def, &chosen) {
            own.push((n, Arc::new(changed)));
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
