//! What each symbol is called in each place its sheet is used.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{PinDef, PinKind, Sheet, Symbol, SymbolDef, SymbolInstance};

use super::sheet::Part;

/// The version of the top sheet from which a power symbol names its net itself.
pub(crate) const PINS_NAME_POWER_BEFORE: u32 = 20230221;

/// What KiCad 6 keeps in the top sheet about one use of a symbol.
pub(super) struct OldSymbol {
    pub reference: Arc<str>,
    pub unit: u32,
    pub value: Arc<str>,
    pub footprint: Arc<str>,
}

/// What the age of the top sheet means for every sheet.
pub(super) struct Old {
    /// By the path of the symbol.
    symbols: HashMap<String, OldSymbol>,
    /// Whether the hidden pin of a power symbol names its net.
    pins_name_power: bool,
    top_uuid: Arc<str>,
}

impl Old {
    pub fn of(top: &mut Part, version: u32) -> Self {
        Self {
            symbols: std::mem::take(&mut top.old_symbols),
            pins_name_power: version < PINS_NAME_POWER_BEFORE,
            top_uuid: top.sheet.uuid.clone(),
        }
    }

    fn symbol(&self, sheet_path: &str, uuid: &str) -> Option<&OldSymbol> {
        // KiCad 6 left the top sheet out of these paths, and the versions just after it did not.
        let full = format!("{sheet_path}/{uuid}");
        let short = full.strip_prefix(&format!("/{}", self.top_uuid)).unwrap_or(&full);
        self.symbols.get(short).or_else(|| self.symbols.get(&full))
    }
}

/// The sheet, with one instance on each symbol for each path in `uses`.
pub(super) fn settle(mut sheet: Sheet, uses: &[&Arc<str>], old: &Old) -> Sheet {
    for symbol in Arc::make_mut(&mut sheet.symbols) {
        name_in_every_use(symbol, uses, old);
        let def = symbol.def.map(|n| &sheet.library[n]);
        if let Some(def) = def.filter(|_| old.pins_name_power) {
            show_net_of_pin(symbol, def);
        }
    }
    sheet
}

fn name_in_every_use(symbol: &mut Symbol, uses: &[&Arc<str>], old: &Old) {
    let given = std::mem::take(&mut symbol.instances);
    let usual = symbol.properties.iter().find(|p| &*p.name == "Reference");
    let usual = usual.map(|p| p.text.text.clone()).unwrap_or_default();
    for &path in uses {
        if let Some(own) = given.iter().find(|i| i.path == *path) {
            symbol.instances.push(own.clone());
            continue;
        }
        let (reference, unit) = if let Some(one) = old.symbol(path, &symbol.uuid) {
            take_old_values(symbol, one);
            (one.reference.clone(), one.unit)
        } else if let Some(first) = given.first() {
            (first.reference.clone(), first.unit)
        } else {
            (usual.clone(), symbol.unit)
        };
        symbol.instances.push(SymbolInstance {
            path: path.clone(),
            reference,
            unit,
            variants: Vec::new(),
        });
    }
}

fn take_old_values(symbol: &mut Symbol, old: &OldSymbol) {
    for property in &mut symbol.properties {
        match &*property.name {
            "Value" if !old.value.is_empty() => property.text.text = old.value.clone(),
            "Footprint" if !old.footprint.is_empty() => property.text.text = old.footprint.clone(),
            _ => {}
        }
    }
}

/// The pin that names the net of a power symbol in such a file.
pub(crate) fn naming_pin(def: &SymbolDef) -> Option<&PinDef> {
    let pin = def.units.iter().flat_map(|unit| &unit.pins).next();
    pin.filter(|pin| def.power && pin.kind == PinKind::PowerIn && !pin.visible)
}

/// The hidden pin of an old power symbol named the net, whatever the symbol said. KiCad shows that name.
fn show_net_of_pin(symbol: &mut Symbol, def: &SymbolDef) {
    let value = symbol.properties.iter_mut().find(|p| &*p.name == "Value");
    if let Some((pin, value)) = naming_pin(def).zip(value) {
        value.text.text = pin.name.clone();
    }
}
