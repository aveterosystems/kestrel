//! One use of a sheet. References, units and text variables differ from one use to the next.
//!
//! `variables` fills in the texts, and `paper` knows the sizes of pages.

mod paper;
mod variables;

use ecad_model::*;

use crate::Nets;
use crate::symbol::{property, unit_letters};
pub use paper::{PAPER_SIZES, Paper, PaperSize, paper};

/// One use of a sheet, to ask what its texts say there.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub schematic: &'a Schematic,
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    /// Fills in the names of nets, once they are known.
    pub nets: Option<&'a Nets>,
}

/// Whose text it is, which decides what its variables mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Sheet,
    Symbol(usize),
    Label(usize),
    /// A child sheet.
    Child(usize),
}

impl<'a> Page<'a> {
    /// `None` when there is no such use, or its sheet is missing.
    pub fn new(schematic: &'a Schematic, instance: usize) -> Option<Self> {
        let page = Self {
            schematic,
            instance,
            nets: None,
        };
        page.schematic
            .sheets
            .get(page.schematic.instances.get(instance)?.sheet)?;
        Some(page)
    }

    fn place(&self) -> &'a SheetInstance {
        &self.schematic.instances[self.instance]
    }

    /// The sheet this is a use of.
    pub fn sheet(&self) -> &'a Sheet {
        &self.schematic.sheets[self.place().sheet]
    }

    fn of(&self, symbol: &'a Symbol) -> Option<&'a SymbolInstance> {
        symbol.instances.iter().find(|i| i.path == self.place().path)
    }

    /// Which unit of its part the symbol is here.
    pub fn unit(&self, symbol: &'a Symbol) -> u32 {
        self.of(symbol).map_or(symbol.unit, |i| i.unit)
    }

    /// Without the letter of its unit.
    pub fn reference(&self, symbol: &'a Symbol) -> &'a str {
        let own = self.of(symbol).map(|i| &*i.reference).filter(|r| !r.is_empty());
        own.or_else(|| property(&symbol.properties, "Reference"))
            .filter(|r| !r.is_empty())
            .unwrap_or("U?")
    }

    /// With the letter of its unit, if it has several.
    pub fn full_reference(&self, symbol: &'a Symbol) -> String {
        let def = symbol.def.and_then(|d| self.sheet().library.get(d));
        let several = def.is_some_and(|d| d.units.iter().any(|u| u.unit > 1));
        let letters = if several {
            unit_letters(self.unit(symbol))
        } else {
            String::new()
        };
        format!("{}{letters}", self.reference(symbol))
    }

    /// The names of the sheets on the way here, `/power/input/`.
    pub fn path(&self) -> String {
        let mut names = vec![];
        let mut at = Some(self.place());
        while let Some(i) = at.filter(|i| i.parent.is_some()) {
            names.push(i.name.replace('/', "{slash}"));
            // Parents always come first, so this ends.
            at = i.parent.and_then(|p| self.schematic.instances.get(p));
        }
        names.iter().rev().fold("/".to_owned(), |all, n| all + n + "/")
    }
}
