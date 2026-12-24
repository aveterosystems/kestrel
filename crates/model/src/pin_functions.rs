//! Choosing another function for the pins of a symbol.

use std::sync::Arc;

use crate::{PinFunction, SymbolDef};

impl SymbolDef {
    /// This symbol, at place `at` in its library, with other functions for some pins, given as the numbers of
    /// the pins and the names of the functions. `None` when it does not offer any of them.
    pub fn with_functions(&self, at: usize, chosen: &[(Arc<str>, Arc<str>)]) -> Option<SymbolDef> {
        let mut out = SymbolDef {
            plain: Some(at),
            ..self.clone()
        };
        let mut found = false;
        for pin in out.units.iter_mut().flat_map(|u| &mut u.pins) {
            let Some((_, name)) = chosen.iter().find(|(number, _)| *number == pin.number) else {
                continue;
            };
            let is_it = |f: &&PinFunction| f.pin == pin.number && f.name == *name;
            if let Some(function) = self.functions.iter().find(is_it) {
                (pin.name, pin.kind, pin.shape) = (function.name.clone(), function.kind, function.shape);
                found = true;
            }
        }
        found.then_some(out)
    }

    /// The functions chosen for the pins of this symbol, as [`Self::with_functions`] takes them. `plain` is the
    /// symbol as its library has it.
    pub fn chosen_functions(&self, plain: &SymbolDef) -> Vec<(Arc<str>, Arc<str>)> {
        let pins = |def: &SymbolDef| def.units.iter().flat_map(|u| u.pins.clone()).collect::<Vec<_>>();
        let mut chosen: Vec<(Arc<str>, Arc<str>)> = Vec::new();
        for (own, usual) in pins(self).into_iter().zip(pins(plain)) {
            let is_known = chosen.iter().any(|(number, _)| *number == own.number);
            if own != usual && !is_known {
                chosen.push((own.number, own.name));
            }
        }
        chosen
    }
}
