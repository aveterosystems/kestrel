//! Making a symbol from the list of pins in a datasheet, or as a changed copy of one that a library has.

use std::sync::Arc;

use ecad_make::symbol::{Change, Made, Part, Renumbered, changed, from_table, make};
use ecad_model::LibraryFootprint;
use ecad_parts::{MadePart, MadeParts, plain_layers};
use serde_json::{Value, json};

use super::{NewPart, check_name, checks, source};
use crate::{
    Action, Kind,
    given::Given,
    kinds::{circuit::parts, fields},
    words::counted,
};

pub(crate) const KIND: Kind = Kind {
    name: "make_symbol",
    about: "Makes a symbol that no library has, with every pin in the datasheet. With copy_of it copies one that \
            nearly fits and adds pins, such as that of an exposed pad, or changes numbers. Make its footprint first: \
            each pin needs a pad and each pad a pin.",
    takes: || {
        let text = |about: &str| json!({ "type": "string", "description": about });
        json!({
            "name": text("The part, such as BMP390."),
            "footprint": text("Library and name."),
            "source": text("Document and page of the pins."),
            "pins": text("A line a pin under the titles \"number, name, type, group, unit\". type: input, output, bidirectional, \
                          power, ground, passive, nc. Pads of one pin: 3 8 9. ~{CS} has a bar."),
            "copy_of": text("Id of the symbol to copy."),
            "numbers": { "type": "object", "description": "For a copy: {\"2\": \"3\"} puts pin 2 on pad 3." },
            "reference": text("Its letters. Default U."),
            "description": { "type": "string" },
            "datasheet": text("Its address."),
        })
    },
    needs: &["name", "footprint", "source"],
    verbs: ("Making", "Made", "Couldn't make"),
    object: "a symbol",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let source = source(given)?;
    let id = text(given, "footprint")?;
    let footprint = footprint(given, id)?;
    let made = made(given, id)?;
    let name = text(given, "name")?;
    check_name(given, name, true)?;
    checks::pins(&made.symbol, &footprint.footprint)?;
    let pins = made.symbol.units.iter().map(|unit| unit.pins.len()).sum();
    let mut said = format!("Made symbol {} for {id}, {}", MadeParts::id(name), counted(pins, "pin"));
    let units = made.symbol.units.iter().filter(|unit| !unit.pins.is_empty());
    match units.count() {
        0 | 1 => said.push('.'),
        units => said += &format!(" in {units} units."),
    }
    let wrong = ecad_check::symbol::check(&made.symbol);
    let wrong = wrong.into_iter().map(|finding| finding.text);
    let part = MadePart::symbol(made.symbol, &made.text, source).map_err(|why| why.to_string())?;
    let notes: Vec<String> = made.notes.into_iter().chain(wrong).collect();
    Ok(Action::MakePart(Box::new(NewPart {
        left: notes.clone(),
        part: MadePart { notes, ..part },
        said,
    })))
}

fn made(given: &Given, footprint: &str) -> Result<Made, String> {
    let pins = match text(given, "pins")? {
        "" => vec![],
        table => from_table(table)?,
    };
    let name = text(given, "name")?.to_owned();
    let numbers = numbers(&given.given["numbers"])?;
    let copied = text(given, "copy_of")?;
    if !copied.is_empty() {
        if pins.is_empty() && numbers.is_empty() {
            return Err("Give the copy pins to add, or numbers to change.".into());
        }
        let (_, symbol) = parts::symbol(given, copied)?;
        let change = Change {
            name,
            footprint: footprint.to_owned(),
            add: pins,
            numbers,
        };
        return changed(&symbol, &change);
    }
    if !numbers.is_empty() {
        return Err("numbers go with copy_of. In pins each pin has its number already.".into());
    }
    make(&Part {
        name,
        reference: text(given, "reference")?.to_owned(),
        description: text(given, "description")?.to_owned(),
        datasheet: text(given, "datasheet")?.to_owned(),
        footprint: footprint.to_owned(),
        pins,
        ..Part::default()
    })
}

/// The footprint that the pins are held against.
pub(super) fn footprint(given: &Given, id: &str) -> Result<Arc<LibraryFootprint>, String> {
    let name: Arc<str> = id.into();
    let mut found = given
        .libraries
        .footprints(&Arc::new(plain_layers()), std::slice::from_ref(&name));
    match found.by_name.remove(&name) {
        Some(read) => read.map_err(|why| format!("Couldn't read {id}. {why}")),
        None => {
            fields::footprint(given, id)?;
            Err(format!("There's no footprint {id}. Make it first."))
        }
    }
}

fn text<'a>(given: &'a Given, key: &str) -> Result<&'a str, String> {
    match &given.given[key] {
        Value::Null => Ok(""),
        value => match value.as_str() {
            Some(text) => Ok(text.trim()),
            None => Err(format!("{key} has to be a text.")),
        },
    }
}

fn numbers(given: &Value) -> Result<Vec<Renumbered>, String> {
    let shape = "numbers has to be the new number by the old one, such as {\"2\": \"3\"}.";
    let all = match given {
        Value::Null => return Ok(vec![]),
        all => all.as_object().ok_or(shape)?,
    };
    let one = |(from, to): (&String, &Value)| {
        let (from, to) = (from.clone(), to.as_str().ok_or(shape)?.to_owned());
        Ok(Renumbered { from, to })
    };
    all.iter().map(one).collect()
}
