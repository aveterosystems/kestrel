//! Placing symbols from a library.

use std::sync::Arc;

use ecad_model::*;

use super::Error;
use crate::schematic::draft::check_place;
use crate::schematic::names::new_uuid;
use crate::schematic::uses::{follow_first_use, without_number};
use crate::schematic::work::Work;

/// A symbol to put on a sheet.
#[derive(Clone, Debug)]
pub struct NewSymbol {
    /// The symbol with its text, as `load_symbol` of the file crate gives it, or as another sheet has it.
    pub def: Arc<SymbolDef>,
    /// Its name with its library, such as `Device:R`.
    pub id: Arc<str>,
    pub at: Point,
    /// In quarter turns only.
    pub angle: f64,
    pub mirror: Mirror,
    /// Counted from 1. Parts with several units are placed one unit at a time.
    pub unit: u32,
    /// 1 is the usual body, and 2 the other one.
    pub body: u32,
    /// `None` takes the letters of the library with a question mark. The other units of a part have its name.
    pub reference: Option<Arc<str>>,
    /// Whether it gets the next free number at once.
    pub numbered: bool,
    /// The fields of a symbol it is like. It says the same in all of them but its reference.
    pub like: Vec<SchProperty>,
}

impl NewSymbol {
    /// A symbol as its library has it, with a number of its own.
    pub fn new(def: Arc<SymbolDef>, at: Point) -> Self {
        Self {
            id: def.id.clone(),
            def,
            at,
            angle: 0.0,
            mirror: Mirror::None,
            unit: 1,
            body: 1,
            reference: None,
            numbered: true,
            like: vec![],
        }
    }

    fn check(&self) -> Result<(), Error> {
        check_place(self.at)?;
        if self.id.matches(':').count() > 1 {
            // KiCad would not open the file.
            return Err(Error::Unfit("The name of a symbol has one colon at most."));
        }
        if ![0.0, 90.0, 180.0, 270.0].contains(&self.angle) {
            return Err(Error::Unfit("A symbol can only be turned in quarters."));
        }
        let has = |unit: u32, body: u32| {
            let mut units = self.def.units.iter();
            units.any(|u| [0, unit].contains(&u.unit) && [0, body].contains(&u.body))
        };
        if self.unit == 0 || !has(self.unit, self.body) {
            return Err(Error::Unfit("The symbol has no such unit."));
        }
        Ok(())
    }
}

/// Puts a symbol on a sheet, and returns its number. `paths` are the uses of the sheet.
pub(super) fn place(work: &mut Work, new: &NewSymbol, paths: &[Arc<str>]) -> Result<u32, Error> {
    new.check()?;
    let def = work.take_in(&new.id, &new.def, None)?;
    let src = work.new_source();
    let mut symbol = Symbol {
        uuid: new_uuid(),
        def: Some(def),
        id: new.id.clone(),
        place: Placement {
            at: new.at,
            angle: new.angle,
        },
        mirror: new.mirror,
        unit: new.unit,
        body: new.body,
        in_bom: new.def.in_bom,
        on_board: new.def.on_board,
        in_positions: true,
        do_not_fit: false,
        properties: Vec::new(),
        instances: Vec::new(),
        src,
    };
    symbol.properties = new.def.properties.iter().map(|p| on_sheet(&symbol, p)).collect();
    for field in new.like.iter().filter(|field| &*field.name != "Reference") {
        match symbol.properties.iter_mut().find(|own| own.name == field.name) {
            Some(own) => own.text.text = field.text.text.clone(),
            None => {
                let mut added = field.clone();
                (added.text.at, added.text.src) = (new.at, None);
                symbol.properties.push(added);
            }
        }
    }
    let usual = crate::schematic::uses::field(&symbol, "Reference").unwrap_or("U".into());
    let reference = new.reference.clone().unwrap_or_else(|| without_number(&usual).into());
    let instance = |path: &Arc<str>| SymbolInstance {
        path: path.clone(),
        reference: reference.clone(),
        unit: new.unit,
    };
    symbol.instances = paths.iter().map(instance).collect();
    follow_first_use(&mut symbol);
    work.symbols.push(symbol);
    src.ok_or(Error::Unfit("There is no room for more symbols."))
}

/// A field of a library symbol, where it is on the sheet.
fn on_sheet(symbol: &Symbol, field: &SchProperty) -> SchProperty {
    let mut field = field.clone();
    let text = &mut field.text;
    let look = (text.angle, text.style.h, text.style.v);
    (text.angle, text.style.h, text.style.v) = symbol.field_on_sheet(look);
    text.at = symbol.apply(text.at);
    text.src = None;
    field
}
