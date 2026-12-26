//! What is said of a symbol as a whole, its fields, and the other functions of its pins.

use std::sync::Arc;

use ecad_model::*;

use super::{Item, units::LOCKED};
use crate::Error;

/// The fields every symbol has, which can be neither taken away nor renamed.
pub const MANDATORY: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/// What is said of the symbol as a whole.
#[derive(Clone, Debug, PartialEq)]
pub enum SymbolSetting {
    /// Its own name, without that of its library. The value follows when it was the name, as KiCad makes it.
    Name(Arc<str>),
    /// A power symbol names a net wherever it is placed, and is no part.
    Power(bool),
    PinNumbersShown(bool),
    PinNamesShown(bool),
    /// How far pin names stand inside the body. Zero puts them over the pins instead.
    PinNameOffset(Nm),
    InBom(bool),
    OnBoard(bool),
    /// Whether any unit can stand for another.
    Interchangeable(bool),
}

impl SymbolSetting {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Name(_) => "Rename",
            Self::Power(_) => "Change power symbol",
            Self::PinNumbersShown(_) | Self::PinNamesShown(_) | Self::PinNameOffset(_) => "Change pin text",
            Self::InBom(_) | Self::OnBoard(_) => "Change where the part goes",
            Self::Interchangeable(_) => "Change interchangeable units",
        }
    }
}

pub(super) fn is_mandatory(name: &str) -> bool {
    MANDATORY.contains(&name)
}

pub(super) fn set(s: &mut SymbolDef, to: &SymbolSetting) -> Result<(), Error> {
    match to {
        SymbolSetting::Name(name) => rename(s, name)?,
        SymbolSetting::Power(on) if *on && s.units.iter().any(|u| u.body == 2) => {
            return Err(Error::Unfit(
                "A power symbol has one body style. Take the alternate one away first.",
            ));
        }
        SymbolSetting::Power(on) => s.power = *on,
        SymbolSetting::PinNumbersShown(on) => s.show_pin_numbers = *on,
        SymbolSetting::PinNamesShown(on) => s.show_pin_names = *on,
        SymbolSetting::PinNameOffset(offset) if *offset < 0 => {
            return Err(Error::Unfit("Pin names cannot stand outside the body."));
        }
        SymbolSetting::PinNameOffset(offset) => s.pin_name_offset = *offset,
        SymbolSetting::InBom(on) => s.in_bom = *on,
        SymbolSetting::OnBoard(on) => s.on_board = *on,
        SymbolSetting::Interchangeable(on) => interchangeable(s, *on),
    }
    Ok(())
}

/// Takes away the field that locks the units, or puts it in before the keywords, where KiCad has it.
fn interchangeable(s: &mut SymbolDef, on: bool) {
    s.properties.retain(|p| &*p.name != LOCKED);
    if on {
        return;
    }
    let mut locked = new_field(LOCKED);
    locked.text.visible = true;
    let at = s.properties.iter().position(|p| p.name.starts_with("ki_"));
    s.properties.insert(at.unwrap_or(s.properties.len()), locked);
}

/// A symbol is found by its library and name, so the name can be neither empty nor hold what separates those.
fn rename(s: &mut SymbolDef, name: &str) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() || name.contains([':', '/', '\\', '"']) {
        return Err(Error::Unfit("A symbol's name cannot be empty or hold : / \\ or \"."));
    }
    let (library, old) = s.id.split_once(':').unwrap_or(("", &s.id));
    let old = old.to_owned();
    s.id = if library.is_empty() {
        name.into()
    } else {
        format!("{library}:{name}").into()
    };
    let value = s.properties.iter_mut().find(|p| &*p.name == "Value");
    if let Some(value) = value.filter(|v| *v.text.text == *old) {
        value.text.text = name.into();
    }
    Ok(())
}

/// A hidden field of the user's own, at the origin. Field names are kept apart from each other.
pub(super) fn add_field(s: &mut SymbolDef, name: &str) -> Result<Item, Error> {
    let name = name.trim();
    check_field_name(s, name)?;
    s.properties.push(new_field(name));
    Ok(Item::Field(s.properties.len() as u32 - 1))
}

/// A hidden field with nothing in it, at the origin, in letters of the usual size.
/// A symbol with nothing drawn yet, as KiCad makes one: its mandatory fields, with the reference above the origin and
/// the value below it, and one unit.
pub fn new_symbol(id: &str) -> SymbolDef {
    let name = id.split_once(':').map_or(id, |(_, name)| name);
    let field = |field: &str, text: &str, y: Nm| {
        let mut made = new_field(field);
        (made.text.text, made.text.at.y, made.text.visible) = (text.into(), y, y != 0);
        made
    };
    SymbolDef {
        id: id.into(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 508_000,
        in_bom: true,
        on_board: true,
        properties: vec![
            field("Reference", "U", -2_540_000),
            field("Value", name, 2_540_000),
            field("Footprint", "", 0),
            field("Datasheet", "", 0),
            field("Description", "", 0),
        ],
        units: vec![UnitDef {
            unit: 1,
            body: 1,
            shapes: vec![],
            texts: vec![],
            pins: vec![],
        }],
        ..Default::default()
    }
}

fn new_field(name: &str) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: SchText {
            text: "".into(),
            at: Point::ZERO,
            angle: 0.0,
            style: TextStyle {
                size: (1_270_000, 1_270_000),
                thickness: None,
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            visible: false,
            boxed: None,
            src: None,
        },
    }
}

pub(super) fn rename_fields(s: &mut SymbolDef, items: &[Item], name: &str) -> Result<(), Error> {
    let fields: Vec<u32> = items
        .iter()
        .filter_map(|i| if let Item::Field(k) = *i { Some(k) } else { None })
        .collect();
    let [k] = fields[..] else {
        return match fields.is_empty() {
            true => Ok(()),
            false => Err(Error::Unfit("Give each field its name by itself.")),
        };
    };
    let name = name.trim();
    let old = &s.properties[k as usize].name;
    if **old == *name {
        return Ok(());
    }
    if is_mandatory(old) {
        return Err(Error::Unfit("The fields every symbol has keep their names."));
    }
    check_field_name(s, name)?;
    s.properties[k as usize].name = name.into();
    Ok(())
}

fn check_field_name(s: &SymbolDef, name: &str) -> Result<(), Error> {
    if name.is_empty() || name.contains('"') {
        return Err(Error::Unfit("A field needs a name without quotes."));
    }
    if s.properties.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err(Error::Unfit("The symbol has a field of that name already."));
    }
    Ok(())
}

/// Another function for the pins with a number, named on from those it has, of the pin's own kind.
pub(super) fn add_alternate(s: &mut SymbolDef, pin: &str) -> Result<(), Error> {
    let found = s.units.iter().flat_map(|u| &u.pins).find(|p| &*p.number == pin);
    let pin = found.ok_or(Error::Unfit("The symbol has no pin with that number."))?;
    let taken = |name: &str| s.functions.iter().any(|f| f.pin == pin.number && &*f.name == name);
    let name = (1..)
        .map(|n| format!("ALT{n}"))
        .find(|name| !taken(name))
        .unwrap_or_default();
    s.functions.push(PinFunction {
        pin: pin.number.clone(),
        name: name.into(),
        kind: pin.kind,
        shape: PinShape::Line,
    });
    Ok(())
}

pub(super) fn set_alternate(s: &mut SymbolDef, at: usize, to: PinFunction) -> Result<(), Error> {
    let old = s
        .functions
        .get(at)
        .ok_or(Error::Unfit("That function is no longer there."))?;
    if to.pin != old.pin {
        return Err(Error::Unfit("A function stays with its pin."));
    }
    if to.name.trim().is_empty() {
        return Err(Error::Unfit("A function needs a name."));
    }
    let taken = (s.functions.iter().enumerate()).any(|(n, f)| n != at && f.pin == to.pin && f.name == to.name);
    if taken {
        return Err(Error::Unfit("The pin has a function of that name already."));
    }
    s.functions[at] = to;
    Ok(())
}

pub(super) fn remove_alternate(s: &mut SymbolDef, at: usize) -> Result<(), Error> {
    if at >= s.functions.len() {
        return Err(Error::Unfit("That function is no longer there."));
    }
    s.functions.remove(at);
    Ok(())
}
