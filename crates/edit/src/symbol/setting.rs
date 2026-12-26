//! One property of what is selected in a symbol: of pins, drawings, texts or fields.

use std::sync::Arc;

use ecad_model::*;

use super::command::{New, add, check};
use super::{Item, whole};
use crate::{Error, footprint::first_point};

/// A property to give everything selected that has it.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// Where a pin's end, a text or a field is, or where a drawing starts.
    X(Nm),
    Y(Nm),
    /// Of pins.
    Number(Arc<str>),
    Name(Arc<str>),
    Kind(PinKind),
    Shape(PinShape),
    Length(Nm),
    /// The way a pin runs from its end to the body, in degrees: 0 is right and 90 is up.
    Orientation(f64),
    /// Of pins, texts and fields.
    Visible(bool),
    /// Of the strokes of drawings. Zero is the usual width.
    Width(Nm),
    Fill(SchFill),
    /// What a text says, or the value of a field.
    Text(Arc<str>),
    /// The height and width of letters, of texts, fields, and pins' names and numbers.
    TextSize(Nm),
    /// Of texts and fields.
    Angle(f64),
    /// The name of a field of the user's own.
    FieldName(Arc<str>),
    /// Puts pins, drawings and texts in another unit, or with 0 in every unit.
    Unit(u32),
    /// Puts them in another body style, or with 0 in both.
    Body(u32),
}

impl Setting {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::X(_) | Self::Y(_) => "Move",
            Self::Number(_) => "Renumber pin",
            Self::Name(_) => "Rename pin",
            Self::Kind(_) => "Change electrical type",
            Self::Shape(_) => "Change pin shape",
            Self::Length(_) => "Change pin length",
            Self::Orientation(_) => "Change pin orientation",
            Self::Visible(true) => "Show",
            Self::Visible(false) => "Hide",
            Self::Width(_) => "Change width",
            Self::Fill(_) => "Change fill",
            Self::Text(_) => "Change text",
            Self::TextSize(_) => "Change text size",
            Self::Angle(_) => "Rotate",
            Self::FieldName(_) => "Rename field",
            Self::Unit(_) => "Change unit",
            Self::Body(_) => "Change body style",
        }
    }
}

/// Gives the setting to every item that has it, and gives what to select then.
pub(super) fn set(s: &mut SymbolDef, items: &[Item], to: &Setting) -> Result<Vec<Item>, Error> {
    check(s, items)?;
    match to {
        Setting::Unit(unit) => return regroup(s, items, |_, body| (*unit, body)),
        Setting::Body(body) => return regroup(s, items, |unit, _| (unit, *body)),
        Setting::Number(number) => renumber(s, items, number)?,
        Setting::FieldName(name) => whole::rename_fields(s, items, name)?,
        _ => {}
    }
    for &item in items {
        match item {
            Item::Pin(u, k) => set_pin(&mut s.units[u as usize].pins[k as usize], to)?,
            Item::Shape(u, k) => set_shape(&mut s.units[u as usize].shapes[k as usize], to)?,
            Item::Text(u, k) => set_text(&mut s.units[u as usize].texts[k as usize], to)?,
            Item::Field(k) => set_text(&mut s.properties[k as usize].text, to)?,
        }
    }
    Ok(items.to_vec())
}

/// What a new or changed pin may not be.
pub(super) fn check_pin(pin: &PinDef) -> Result<(), Error> {
    if pin.number.trim().is_empty() {
        return Err(Error::Unfit("A pin needs a number."));
    }
    if pin.number.contains(char::is_whitespace) {
        return Err(Error::Unfit("Pin numbers can't contain spaces."));
    }
    if pin.length < 0 {
        return Err(Error::Unfit("The pin length can't be negative."));
    }
    if pin.angle.rem_euclid(90.0) != 0.0 {
        return Err(Error::Unfit("Pins can only point right, up, left or down."));
    }
    Ok(())
}

fn set_pin(pin: &mut PinDef, to: &Setting) -> Result<(), Error> {
    match to {
        Setting::X(x) => pin.at.x = *x,
        Setting::Y(y) => pin.at.y = *y,
        Setting::Name(name) => pin.name = name.trim().into(),
        Setting::Kind(kind) => pin.kind = *kind,
        Setting::Shape(shape) => pin.shape = *shape,
        Setting::Length(length) => pin.length = *length,
        Setting::Orientation(angle) => pin.angle = angle.rem_euclid(360.0),
        Setting::Visible(on) => pin.visible = *on,
        Setting::TextSize(size) => (pin.name_size, pin.number_size) = (*size, *size),
        _ => return Ok(()),
    }
    check_pin(pin)
}

fn set_shape(shape: &mut SchShape, to: &Setting) -> Result<(), Error> {
    match to {
        Setting::X(_) | Setting::Y(_) => {
            let start = first_point(&shape.kind);
            let x = if let Setting::X(x) = to { *x } else { start.x };
            let y = if let Setting::Y(y) = to { *y } else { start.y };
            let by = Point::new(x, y) - start;
            shape.kind.each_point(|p| *p = *p + by);
        }
        Setting::Width(width) if *width < 0 => return Err(Error::Unfit("The line width can't be negative.")),
        Setting::Width(width) => shape.width = *width,
        Setting::Fill(fill) => shape.fill = *fill,
        _ => {}
    }
    Ok(())
}

fn set_text(text: &mut SchText, to: &Setting) -> Result<(), Error> {
    match to {
        Setting::X(x) => text.at.x = *x,
        Setting::Y(y) => text.at.y = *y,
        Setting::Visible(on) => text.visible = *on,
        Setting::Text(words) => text.text = words.clone(),
        Setting::TextSize(size) if *size <= 0 => return Err(Error::Unfit("The text size must be greater than 0.")),
        Setting::TextSize(size) => text.style.size = (*size, *size),
        Setting::Angle(angle) if angle.rem_euclid(90.0) != 0.0 => {
            return Err(Error::Unfit("Symbol text can only be horizontal or vertical."));
        }
        Setting::Angle(angle) => text.angle = angle.rem_euclid(180.0),
        _ => {}
    }
    Ok(())
}

/// A pin that takes another number takes its other functions along, unless another pin keeps the old number.
fn renumber(s: &mut SymbolDef, items: &[Item], number: &Arc<str>) -> Result<(), Error> {
    let number: Arc<str> = number.trim().into();
    let pins: Vec<(u32, u32)> = items
        .iter()
        .filter_map(|i| if let Item::Pin(u, k) = *i { Some((u, k)) } else { None })
        .collect();
    let [(u, k)] = pins[..] else {
        return match pins.is_empty() {
            true => Ok(()),
            false => Err(Error::Unfit("Select one pin to change its number.")),
        };
    };
    let pin = &mut s.units[u as usize].pins[k as usize];
    let old = std::mem::replace(&mut pin.number, number.clone());
    check_pin(pin)?;
    let kept = s.units.iter().flat_map(|u| &u.pins).any(|p| p.number == old);
    if !kept {
        s.functions
            .iter_mut()
            .filter(|f| f.pin == old)
            .for_each(|f| f.pin = number.clone());
    }
    Ok(())
}

/// Moves pins, drawings and texts to the unit and body style `to` gives for the ones they are in.
fn regroup(s: &mut SymbolDef, items: &[Item], to: impl Fn(u32, u32) -> (u32, u32)) -> Result<Vec<Item>, Error> {
    let mut items: Vec<Item> = items.iter().copied().filter(|i| i.unit().is_some()).collect();
    items.sort_unstable_by(|a, b| b.cmp(a));
    items.dedup();
    let mut taken = vec![];
    for item in items {
        let unit = &mut s.units[item.unit().unwrap_or(0) as usize];
        let new = match item {
            Item::Pin(_, k) => New::Pin(unit.pins.remove(k as usize)),
            Item::Shape(_, k) => New::Shape(unit.shapes.remove(k as usize)),
            Item::Text(_, k) => New::Text(unit.texts.remove(k as usize)),
            Item::Field(_) => continue,
        };
        taken.push((to(unit.unit, unit.body), new));
    }
    let mut selected = vec![];
    for ((unit, body), new) in taken.into_iter().rev() {
        selected.extend(add(s, unit, body, vec![new])?);
    }
    Ok(selected)
}
