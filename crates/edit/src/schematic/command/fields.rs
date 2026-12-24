//! Changing the fields of symbols, labels and child sheets.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use super::Error;
use crate::schematic::item::Picked;
use crate::schematic::work::Work;

/// What to change about a field.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldSetting {
    /// What it says. A symbol or child sheet that does not have the field gets it, hidden.
    Value(Arc<str>),
    Place(Point),
    Visible(bool),
    /// Its angle, which is 0 or 90, and how its letters look.
    Look {
        angle: f64,
        style: TextStyle,
    },
    Name(Arc<str>),
    Remove,
}

/// Fields that every symbol and child sheet has.
const KEPT: [&str; 7] = [
    "Reference",
    "Value",
    "Footprint",
    "Datasheet",
    "Description",
    "Sheetname",
    "Sheetfile",
];

/// Changes one field of everything chosen that has it.
pub(super) fn change(work: &mut Work, picked: &Picked, name: &str, setting: &FieldSetting) -> Result<(), Error> {
    if KEPT.contains(&name) && matches!(setting, FieldSetting::Name(_) | FieldSetting::Remove) {
        return Err(Error::Unfit("Every symbol and sheet needs that field."));
    }
    for symbol in work.symbols.iter_mut().filter(|s| picked.has(s.src)) {
        let at = symbol.place.at;
        change_in(&mut symbol.properties, name, setting, Some(at))?;
    }
    for child in work.children.iter_mut().filter(|c| picked.has(c.src)) {
        let at = child.at;
        change_in(&mut child.properties, name, setting, Some(at))?;
        child.name = value_in(&child.properties, "Sheetname").unwrap_or(child.name.clone());
    }
    for label in work.labels.iter_mut().filter(|l| picked.has(l.src)) {
        change_in(&mut label.properties, name, setting, None)?;
    }
    Ok(())
}

fn value_in(fields: &[SchProperty], name: &str) -> Option<Arc<str>> {
    fields.iter().find(|p| &*p.name == name).map(|p| p.text.text.clone())
}

/// `new_at` is where a field goes that was not there, if one may be added.
fn change_in(
    fields: &mut Vec<SchProperty>,
    name: &str,
    setting: &FieldSetting,
    new_at: Option<Point>,
) -> Result<(), Error> {
    if let FieldSetting::Name(new) = setting
        && (new.trim().is_empty() || fields.iter().any(|p| p.name == *new && *p.name != *name))
    {
        return Err(Error::Unfit("A field needs a name that no other field has."));
    }
    let Some(n) = fields.iter().position(|p| *p.name == *name) else {
        if let (FieldSetting::Value(value), Some(at)) = (setting, new_at) {
            fields.push(new_field(name, value, at));
        }
        return Ok(());
    };
    let text = &mut fields[n].text;
    match setting {
        FieldSetting::Value(value) => text.text = value.clone(),
        FieldSetting::Place(at) => text.at = *at,
        FieldSetting::Visible(visible) => text.visible = *visible,
        FieldSetting::Look { angle, style } => {
            if ![0.0, 90.0].contains(angle) {
                return Err(Error::Unfit("A field is level or upright."));
            }
            (text.angle, text.style) = (*angle, style.clone());
        }
        FieldSetting::Name(new) => fields[n].name = new.clone(),
        FieldSetting::Remove => drop(fields.remove(n)),
    }
    Ok(())
}

pub(super) fn new_field(name: &str, value: &Arc<str>, at: Point) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: SchText {
            text: value.clone(),
            at,
            angle: 0.0,
            style: usual_style(),
            visible: false,
            boxed: None,
            src: None,
        },
    }
}

/// Letters as KiCad first makes them.
pub(super) fn usual_style() -> TextStyle {
    TextStyle {
        size: (1_270_000, 1_270_000),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    }
}

/// The references, library names and units of parts whose other units should say the same.
#[derive(Default)]
pub(super) struct Mates(HashSet<(Arc<str>, Arc<str>)>);

impl Mates {
    /// Takes note of the chosen symbols that have several units.
    pub fn add(&mut self, work: &Work, picked: &Picked) {
        for symbol in work
            .symbols
            .iter()
            .filter(|s| picked.has(s.src) && has_units(&work.library, s))
        {
            let known = symbol.instances.iter().filter(|i| !i.reference.ends_with('?'));
            self.0.extend(known.map(|i| (i.reference.clone(), symbol.id.clone())));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The symbols on a sheet that are units of the same parts.
    pub fn on(&self, symbols: &[Symbol]) -> HashSet<u32> {
        let is_mate = |s: &&Symbol| {
            let mut known = s.instances.iter();
            known.any(|i| self.0.contains(&(i.reference.clone(), s.id.clone())))
        };
        symbols.iter().filter(is_mate).filter_map(|s| s.src).collect()
    }
}

fn has_units(library: &[Arc<SymbolDef>], symbol: &Symbol) -> bool {
    let def = symbol.def.and_then(|d| library.get(d));
    def.is_some_and(|d| d.units.iter().any(|u| u.unit > 1))
}
