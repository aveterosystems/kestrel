//! The parts to draw, one piece for each unit.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Page;

use super::{Group, Origin, Piece, PiecePin};
use crate::sections::Sections;
use crate::symbols::{SIZE, Shown, letters};
use crate::{Error, NewPart};

/// Gives every new part without a number the next free one, and says what each is called now.
pub(crate) fn number_parts(schematic: &Schematic, parts: &[NewPart]) -> Result<Vec<Arc<str>>, Error> {
    let mut used: HashSet<Arc<str>> = HashSet::new();
    for symbol in schematic.sheets.iter().flat_map(|sheet| sheet.symbols.iter()) {
        used.extend(symbol.instances.iter().map(|one| one.reference.clone()));
    }
    let mut called = HashSet::new();
    for part in parts {
        if part.reference.is_empty() || part.reference.contains('.') {
            return Err(Error::Unfit(format!("“{}” can't be a reference.", part.reference)));
        }
        if !called.insert(&part.reference) || used.contains(&part.reference) && !part.reference.contains('?') {
            return Err(Error::Unfit(format!("There's already a {}.", part.reference)));
        }
    }
    used.extend(parts.iter().map(|part| part.reference.clone()));
    let numbered = parts.iter().map(|part| {
        let Some((letters, _)) = part.reference.split_once('?') else {
            return part.reference.clone();
        };
        let mut names = (1..).map(|n: u32| -> Arc<str> { format!("{letters}{n}").into() });
        let free = names.find(|name| !used.contains(name));
        let name = free.unwrap_or_else(|| part.reference.clone());
        used.insert(name.clone());
        name
    });
    Ok(numbered.collect())
}

/// The units of a symbol that are placed one by one.
fn units_of(def: &SymbolDef, body: u32) -> BTreeSet<u32> {
    let here = def.units.iter().filter(|u| [0, body].contains(&u.body));
    let units: BTreeSet<u32> = here.map(|u| u.unit).filter(|&unit| unit > 0).collect();
    if units.is_empty() { BTreeSet::from([1]) } else { units }
}

/// The pieces of the new parts, and of the symbols of `page` that are drawn again, whose `groups` are by their uuids.
pub(crate) fn pieces_of(
    parts: &[NewPart],
    names: &[Arc<str>],
    page: &Page,
    again: &[usize],
    groups: &HashMap<Arc<str>, Group>,
    sections: Option<&Sections>,
) -> Vec<Piece> {
    let new = parts.iter().enumerate().flat_map(|(n, part)| {
        let units = units_of(&part.def, 1);
        let several = units.len() > 1;
        let value = part.value.as_deref().or(text_of(&part.def.properties, "Value"));
        let value = value.unwrap_or("").to_owned();
        units.into_iter().map(move |unit| {
            let mut shown = names[n].to_string();
            if several {
                shown += &ecad_nets::unit_letters(unit);
            }
            Piece {
                def: part.def.clone(),
                id: part.id.clone(),
                origin: Origin::New(n),
                reference: names[n].clone(),
                texts: shown_texts(&part.def.properties, [shown, value.clone()]),
                unit,
                body: 1,
                group: part.group.clone().map(|name| Group { name, title: None }),
                section: 0,
                fields: fields_of(part),
                pins: pins_of(&part.def, unit, 1),
            }
        })
    });
    let old = again.iter().filter_map(|&n| {
        let symbol = page.sheet().symbols.get(n)?;
        let def = page.sheet().library.get(symbol.def?)?;
        let unit = page.unit(symbol);
        let value = text_of(&symbol.properties, "Value").unwrap_or("").to_owned();
        Some(Piece {
            def: def.clone(),
            id: symbol.id.clone(),
            origin: Origin::Again(n),
            reference: page.reference(symbol).into(),
            texts: all_shown(symbol, [page.full_reference(symbol), value]),
            unit,
            body: symbol.body,
            group: groups.get(&symbol.uuid).cloned(),
            section: sections.map_or(0, |sections| sections.section(&symbol.uuid)),
            fields: Vec::new(),
            pins: pins_of(def, unit, symbol.body),
        })
    });
    new.chain(old).collect()
}

/// The fields that a request sets.
fn fields_of(part: &NewPart) -> Vec<(Arc<str>, Arc<str>)> {
    let own = [("Value", &part.value), ("Footprint", &part.footprint)];
    let own = own
        .into_iter()
        .filter_map(|(name, text)| Some((name.into(), text.clone()?)));
    own.chain(part.fields.iter().cloned()).collect()
}

fn text_of<'a>(fields: &'a [SchProperty], name: &str) -> Option<&'a str> {
    ecad_nets::property(fields, name)
}

/// What the reference and the value show. References that begin with `#` are KiCad's own and never shown.
fn shown_texts(fields: &[SchProperty], [reference, value]: [String; 2]) -> Vec<Shown> {
    let shown = |name: &str, text: String| {
        let is_visible = fields.iter().any(|p| *p.name == *name && p.text.visible);
        let is_shown = is_visible && text != "~" && !text.starts_with('#');
        Shown {
            name: name.into(),
            text: if is_shown { text } else { String::new() },
            style: letters(SIZE, HAlign::Left, VAlign::Middle),
        }
    };
    vec![shown("Reference", reference), shown("Value", value)]
}

/// The same for a symbol of the sheet, with all else that somebody chose to show, and in the letters it has.
fn all_shown(symbol: &Symbol, texts: [String; 2]) -> Vec<Shown> {
    let more = symbol.properties.iter().filter(|p| {
        let is_other = !matches!(&*p.name, "Reference" | "Value");
        is_other && p.text.visible && !p.text.text.is_empty()
    });
    let more = more.map(|p| Shown {
        name: p.name.clone(),
        text: p.text.text.to_string(),
        style: p.text.style.clone(),
    });
    let mut all = shown_texts(&symbol.properties, texts);
    all.extend(more);
    for shown in &mut all {
        if let Some(field) = symbol.properties.iter().find(|p| p.name == shown.name) {
            shown.style = field.text.style.clone();
        }
    }
    all
}

fn pins_of(def: &SymbolDef, unit: u32, body: u32) -> Vec<PiecePin> {
    let here = def
        .units
        .iter()
        .filter(|u| [0, unit].contains(&u.unit) && [0, body].contains(&u.body));
    let pin = |pin: &PinDef| PiecePin {
        number: pin.number.clone(),
        net: None,
        unused: false,
    };
    here.flat_map(|u| &u.pins).map(pin).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_without_a_number_get_the_next_free_one() {
        let part = |name: &str| NewPart::new(Arc::new(SymbolDef::default()), name);
        let parts = [part("R1"), part("R?"), part("R?b"), part("C?")];
        let names = number_parts(&Schematic::default(), &parts).unwrap();
        assert_eq!(names.iter().map(|n| &**n).collect::<Vec<_>>(), ["R1", "R2", "R3", "C1"]);
        assert!(number_parts(&Schematic::default(), &[part("R1"), part("R1")]).is_err());
    }
}
