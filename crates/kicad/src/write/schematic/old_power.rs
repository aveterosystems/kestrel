//! Power symbols in the files of KiCad 7 and before, where a hidden pin names the net whatever the symbol says.
//!
//! KiCad and [`crate::load_schematic`] take the name of the pin for the value there, so a value that was changed
//! has to be the name of the pin too. A symbol gets a drawing of its own for that, as KiCad gives one to each
//! symbol whose drawing differs from the library.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

use super::UNSAVED;
use super::fields::value_of;
use super::words::Words;
use crate::schematic::{PINS_NAME_POWER_BEFORE, naming_pin};
use crate::{Error, LoadedSchematic, Tree, quote};

/// The schematic with every such pin called what its symbol says.
pub(super) fn with_named_pins<'e>(
    loaded: &LoadedSchematic,
    edited: &'e Schematic,
) -> Result<Cow<'e, Schematic>, Error> {
    let mut named = Cow::Borrowed(edited);
    let top = loaded.files.first().ok_or(UNSAVED)?;
    if top.tree.version() < PINS_NAME_POWER_BEFORE {
        for (n, sheet) in edited.sheets.iter().enumerate() {
            if let Some(sheet) = with_own_drawings(sheet)? {
                Arc::make_mut(&mut named.to_mut().sheets)[n] = Arc::new(sheet);
            }
        }
    }
    Ok(named)
}

fn with_own_drawings(sheet: &Sheet) -> Result<Option<Sheet>, Error> {
    let misnamed = sheet.symbols.iter().enumerate().filter_map(|(n, symbol)| {
        let def = symbol.def?;
        let value = value_of(&symbol.properties, "Value");
        let pin = naming_pin(sheet.library.get(def)?)?;
        (pin.name != value).then_some((n, def, value))
    });
    let misnamed: Vec<_> = misnamed.collect();
    if misnamed.is_empty() {
        return Ok(None);
    }
    let mut sheet = sheet.clone();
    let mut own: HashMap<(usize, Arc<str>), usize> = HashMap::new();
    for (n, def, value) in misnamed {
        let place = match own.get(&(def, value.clone())) {
            Some(&place) => place,
            None => {
                let new = renamed(&sheet.library, def, &value)?;
                let library = Arc::make_mut(&mut sheet.library);
                library.push(Arc::new(new));
                own.insert((def, value), library.len() - 1);
                library.len() - 1
            }
        };
        Arc::make_mut(&mut sheet.symbols)[n].def = Some(place);
    }
    Ok(Some(sheet))
}

/// The drawing at a place under a name that is free, with another name on its first pin.
fn renamed(library: &[Arc<SymbolDef>], place: usize, pin: &Arc<str>) -> Result<SymbolDef, Error> {
    let mut def = (**library.get(place).ok_or(UNSAVED)?).clone();
    let short = def.id.rsplit(':').next().unwrap_or(&def.id).to_owned();
    let mut names = (1..).map(|n| format!("{short}_{n}"));
    let free = names.find(|name| library.iter().all(|other| *other.id != **name));
    def.id = free.ok_or(UNSAVED)?.into();
    if let Some(first) = def.units.iter_mut().flat_map(|unit| &mut unit.pins).next() {
        first.name = pin.clone();
    }
    let mut written = def.written.take().ok_or(UNSAVED)?;
    let old = Tree::parse(written.text.as_bytes().to_vec())?;
    let mut tree = old.clone();
    let pins = old.root().all("symbol").flat_map(|unit| unit.all("pin"));
    let said = pins.take(1).find_map(|pin| pin.get("name")?.arg(0)).ok_or(UNSAVED)?;
    let words = Words {
        version: written.version,
    };
    tree.replace(said.id(), &quote(&words.value(pin)))?;
    written.text = String::from_utf8(tree.to_bytes().into_owned())
        .map_err(|_| UNSAVED)?
        .into();
    def.written = Some(written);
    Ok(def)
}
