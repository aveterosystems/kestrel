//! The schematic as it was, asked by the names that a request uses.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ecad_model::Point;
use ecad_nets::{Nets, Page, pins};

use super::{PinKey, Who};
use crate::{Error, Pin};

/// The schematic as it was.
#[derive(Clone, Copy)]
pub(super) struct Before<'a> {
    pub page: &'a Page<'a>,
    pub nets: &'a Nets,
}

impl Before<'_> {
    /// The symbols of a part, by its reference.
    fn symbols(&self, reference: &str) -> impl Iterator<Item = usize> {
        let symbols = self.page.sheet().symbols.iter().enumerate();
        symbols
            .filter(move |(_, s)| self.page.reference(s) == reference)
            .map(|(n, _)| n)
    }

    pub fn chosen(&self, references: &[Arc<str>]) -> Result<BTreeSet<usize>, Error> {
        let mut chosen = BTreeSet::new();
        for reference in references {
            let before = chosen.len();
            chosen.extend(self.symbols(reference));
            if chosen.len() == before && self.symbols(reference).next().is_none() {
                return Err(Error::Unfit(format!("There's no {reference} on this sheet.")));
            }
        }
        Ok(chosen)
    }

    /// The pins of a name, by their symbols and places in it.
    pub fn pins(&self, pin: &Pin) -> Vec<(usize, usize)> {
        let sheet = self.page.sheet();
        let of = |n: usize| {
            let symbol = &sheet.symbols[n];
            let pins = pins(sheet, symbol, self.page.unit(symbol)).enumerate();
            pins.filter(|(_, p)| p.number == pin.number).map(move |(k, _)| (n, k))
        };
        self.symbols(&pin.part).flat_map(of).collect()
    }

    /// The pins to cut, with those at the same places.
    pub fn cut(&self, wanted: &[Pin]) -> Result<BTreeSet<(usize, usize)>, Error> {
        let mut cut = BTreeSet::new();
        for pin in wanted {
            let found = self.pins(pin);
            if found.is_empty() {
                return Err(Error::Unfit(format!("There's no pin {pin} on this sheet.")));
            }
            for (n, k) in found {
                let (sheet, symbol) = (self.page.sheet(), &self.page.sheet().symbols[n]);
                let places: Vec<Point> = pins(sheet, symbol, self.page.unit(symbol)).map(|p| p.at).collect();
                cut.extend(
                    (0..places.len())
                        .filter(|&other| places[other] == places[k])
                        .map(|k| (n, k)),
                );
            }
        }
        Ok(cut)
    }

    /// The same pins on every use of the sheet.
    pub fn keys(&self, pins: &BTreeSet<(usize, usize)>) -> HashSet<PinKey> {
        let symbols = &self.page.sheet().symbols;
        let keys = pins.iter().flat_map(|&(n, k)| {
            self.uses().map(move |instance| PinKey {
                instance,
                who: Who::Old(symbols[n].uuid.clone()),
                pin: k as u32,
            })
        });
        keys.collect()
    }

    pub fn uses(&self) -> impl Iterator<Item = u32> + use<> {
        let schematic = self.page.schematic;
        let sheet = schematic.instances[self.page.instance].sheet;
        let uses = schematic.instances.iter().enumerate().filter(|(_, i)| i.sheet == sheet);
        uses.map(|(n, _)| n as u32).collect::<Vec<_>>().into_iter()
    }
}
