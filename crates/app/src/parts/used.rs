//! The parts that this project has already.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::Schematic;

use crate::design::{Design, names::by_name};

/// What a schematic uses, by the names of the symbols.
#[derive(Default)]
pub(super) struct Used {
    /// The schematic that was looked through.
    of: Option<Arc<Schematic>>,
    pub symbols: BTreeMap<Arc<str>, Uses>,
}

/// Where a symbol is used.
#[derive(Default)]
pub(super) struct Uses {
    /// The references of its parts, in order.
    pub references: Vec<Arc<str>>,
    /// The footprints they have, each once.
    pub footprints: Vec<Arc<str>>,
}

impl Used {
    /// Whether this is what is used in the design as it is now.
    pub fn is_of(&self, design: &Design) -> bool {
        self.of.as_ref().is_some_and(|of| Arc::ptr_eq(of, &design.schematic))
    }

    /// Looks through a design, unless that was done.
    pub fn keep_up(&mut self, design: &Design) {
        if self.is_of(design) {
            return;
        }
        self.of = Some(design.schematic.clone());
        self.symbols.clear();
        let mut references: Vec<_> = design.facts.symbols.iter().collect();
        references.sort_by(|a, b| by_name(a.0, b.0));
        for (reference, places) in references {
            // Symbols that name a supply are no parts.
            let Some(&(instance, symbol)) = places.first().filter(|_| !reference.starts_with('#')) else {
                continue;
            };
            let sheet = design.schematic.instances.get(instance).map(|used| used.sheet);
            let sheet = sheet.and_then(|sheet| design.schematic.sheets.get(sheet));
            let Some(symbol) = sheet.and_then(|sheet| sheet.symbols.get(symbol as usize)) else {
                continue;
            };
            let uses = self.symbols.entry(symbol.id.clone()).or_default();
            uses.references.push(reference.clone());
            let footprint = symbol.properties.iter().find(|property| &*property.name == "Footprint");
            if let Some(footprint) = footprint.map(|property| &property.text.text)
                && !footprint.is_empty()
                && !uses.footprints.contains(footprint)
            {
                uses.footprints.push(footprint.clone());
            }
        }
    }

    /// Every footprint in use, those of one symbol first.
    pub fn footprints(&self, symbol: &str) -> Vec<String> {
        let own = self.symbols.get(symbol).into_iter();
        let all = own.chain(self.symbols.values()).flat_map(|uses| &uses.footprints);
        all.map(|footprint| footprint.to_string()).collect()
    }
}
