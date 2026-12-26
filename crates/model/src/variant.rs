//! Design variants, as KiCad 10 has them: one project built in more than one way, where a part may be left off or
//! take another value.
//!
//! A variant only says how parts differ from the design as drawn. [`Board::fitted`] and [`Schematic::fitted`] give the
//! design as one variant builds it, for drawing it and for the files a maker gets.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Board, Schematic, Sheet, Symbol};

/// A variant of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variant {
    pub name: Arc<str>,
    pub description: Arc<str>,
}

/// How one part differs in one variant. `None` keeps what the part has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartVariant {
    /// The name of the variant.
    pub name: Arc<str>,
    pub do_not_fit: Option<bool>,
    pub not_in_bom: Option<bool>,
    pub not_in_positions: Option<bool>,
    /// Only the schematic says these two.
    pub not_on_board: Option<bool>,
    pub not_in_simulation: Option<bool>,
    /// Fields with another value, such as `Value` or `Footprint`.
    pub fields: Vec<(Arc<str>, Arc<str>)>,
}

/// The variants of a board, and how its parts differ in them.
#[derive(Clone, Debug, Default)]
pub struct Variants {
    pub list: Arc<Vec<Variant>>,
    /// By the uuid of the footprint, as KiCad keeps them inside it.
    pub parts: Arc<HashMap<Arc<str>, Vec<PartVariant>>>,
}

impl PartVariant {
    /// The value it gives a field, if it changes it.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(n, _)| **n == *name).map(|(_, v)| &**v)
    }

    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        let flags = [self.do_not_fit, self.not_in_bom, self.not_in_positions];
        flags
            .iter()
            .chain(&[self.not_on_board, self.not_in_simulation])
            .all(Option::is_none)
            && self.fields.is_empty()
    }
}

/// The settings of a part for one variant, if it has any.
pub fn variant_of<'a>(variants: &'a [PartVariant], name: &str) -> Option<&'a PartVariant> {
    variants.iter().find(|v| *v.name == *name)
}

/// Puts `settings` in the place of a part's settings for its variant. Settings that change nothing take them away.
pub fn put_variant(variants: &mut Vec<PartVariant>, settings: PartVariant) {
    variants.retain(|v| v.name != settings.name);
    if !settings.is_empty() {
        variants.push(settings);
    }
}

/// Renames a variant in a part's settings, or takes it away when `to` is `None`.
pub fn rename_variant(variants: &mut Vec<PartVariant>, from: &str, to: Option<&Arc<str>>) {
    match to {
        Some(to) => variants
            .iter_mut()
            .filter(|v| *v.name == *from)
            .for_each(|v| v.name = to.clone()),
        None => variants.retain(|v| *v.name != *from),
    }
}

impl Board {
    /// The board as `variant` builds it: parts left off are marked so, and fields take their other values.
    pub fn fitted(&self, variant: &str) -> Board {
        let mut board = self.clone();
        let footprints = Arc::make_mut(&mut board.footprints);
        for part in footprints.iter_mut() {
            let Some(settings) = self
                .variants
                .parts
                .get(&part.uuid)
                .and_then(|all| variant_of(all, variant))
            else {
                continue;
            };
            let part = Arc::make_mut(part);
            let flags = &mut part.flags;
            flags.do_not_fit = settings.do_not_fit.unwrap_or(flags.do_not_fit);
            flags.not_in_bom = settings.not_in_bom.unwrap_or(flags.not_in_bom);
            flags.not_in_positions = settings.not_in_positions.unwrap_or(flags.not_in_positions);
            for (name, value) in &settings.fields {
                match part.properties.iter_mut().find(|p| p.name == *name) {
                    Some(property) => property.value = value.clone(),
                    // shortcut: another footprint only changes the name in the lists, the pads stay; upgrade when
                    // a variant can place another footprint.
                    None if **name == *"Footprint" => part.library = value.clone(),
                    None => {}
                }
            }
        }
        board
    }
}

impl Schematic {
    /// The schematic as `variant` builds one use of a sheet, by its place in [`Schematic::instances`]. The other uses
    /// of that sheet are drawn from their own copy.
    pub fn fitted(&self, variant: &str, instance: usize) -> Schematic {
        let mut schematic = self.clone();
        let Some(path) = self.instances.get(instance).map(|i| i.path.clone()) else {
            return schematic;
        };
        let sheet = self.instances[instance].sheet;
        let settings_of = |symbol: &Symbol| {
            let own = symbol.instances.iter().find(|i| i.path == path)?;
            variant_of(&own.variants, variant).cloned()
        };
        let Some(own) = self
            .sheets
            .get(sheet)
            .filter(|s| s.symbols.iter().any(|y| settings_of(y).is_some()))
        else {
            return schematic;
        };
        let mut symbols = (*own.symbols).clone();
        for symbol in &mut symbols {
            if let Some(settings) = settings_of(symbol) {
                fit_symbol(symbol, &settings);
            }
        }
        Arc::make_mut(&mut schematic.sheets)[sheet] = Arc::new(Sheet {
            symbols: Arc::new(symbols),
            ..(**own).clone()
        });
        schematic
    }
}

fn fit_symbol(symbol: &mut Symbol, settings: &PartVariant) {
    symbol.do_not_fit = settings.do_not_fit.unwrap_or(symbol.do_not_fit);
    symbol.in_bom = settings.not_in_bom.map_or(symbol.in_bom, |not| !not);
    symbol.in_positions = settings.not_in_positions.map_or(symbol.in_positions, |not| !not);
    symbol.on_board = settings.not_on_board.map_or(symbol.on_board, |not| !not);
    for (name, value) in &settings.fields {
        if let Some(property) = symbol.properties.iter_mut().find(|p| p.name == *name) {
            property.text.text = value.clone();
        }
    }
}
