//! Changing what fields of parts say on their sheets, such as values and footprints.

use std::sync::Arc;

use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, names, words::listed};

/// What a field of a part is to say.
#[derive(Clone, Debug, PartialEq)]
pub struct NewField {
    /// Its reference.
    pub part: String,
    /// All its units.
    pub symbols: Vec<SheetItem>,
    pub field: Arc<str>,
    pub to: Arc<str>,
}

pub(crate) const KIND: Kind = Kind {
    name: "set_fields",
    about: "Changes fields of parts in the schematic: Value, Footprint, Datasheet or any other, such as MPN. A field \
            the part doesn't have is added, hidden.",
    takes: || {
        json!({ "parts": {
            "type": "object",
            "description": "Fields by reference: {\"R1\": {\"Value\": \"4k7\", \"Footprint\": \"Resistor_SMD:R_0402_1005Metric\"}}.",
            "additionalProperties": { "type": "object", "additionalProperties": { "type": "string" } },
        } })
    },
    needs: &["parts"],
    verbs: ("Changing fields of", "Changed fields of", "Couldn't change fields of"),
    object: "parts",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let shape = "parts has to be fields by reference, such as {\"R1\": {\"Value\": \"4k7\"}}.";
    let parts = given.given["parts"].as_object().ok_or(shape)?;
    let mut all = Vec::new();
    for (part, fields) in parts {
        let symbols = names::symbols(given.schematic, part)?;
        for (field, to) in fields.as_object().ok_or(shape)? {
            let to = to
                .as_str()
                .ok_or_else(|| format!("{field} of {part} has to be a text."))?;
            check(given, part, field, to)?;
            all.push(NewField {
                part: part.clone(),
                symbols: symbols.clone(),
                field: field.as_str().into(),
                to: to.into(),
            });
        }
    }
    match all.is_empty() {
        true => Err(shape.to_owned()),
        false => Ok(Action::SetFields(all)),
    }
}

fn check(given: &Given, part: &str, field: &str, to: &str) -> Result<(), String> {
    match field {
        "Reference" => Err(format!(
            "{part} keeps its reference. Fields are what can be changed here."
        )),
        "Footprint" => footprint(given, to),
        _ => Ok(()),
    }
}

/// A footprint that no library has would only be found out when the board is updated.
pub(crate) fn footprint(given: &Given, id: &str) -> Result<(), String> {
    let index = &given.libraries.search().index;
    if id.is_empty() || index.footprints.is_empty() || index.find_footprint(id).is_some() {
        return Ok(());
    }
    let name = id.rsplit(':').next().unwrap_or(id).to_lowercase();
    let all = index.footprints.iter();
    let all = all.flat_map(|library| library.footprints.iter().map(move |footprint| library.id(footprint)));
    let all: Vec<String> = all.collect();
    let mut near: Vec<&str> = all
        .iter()
        .map(|near| &**near)
        .filter(|near| near.to_lowercase().contains(&name))
        .collect();
    if near.is_empty() {
        near = names::alike(id, all.iter().map(|near| &**near), 5);
    }
    Err(match near.is_empty() {
        true => format!("There is no footprint {id}. read_symbols names those that fit."),
        false => format!("There is no footprint {id}. Close: {}.", listed(near, 5)),
    })
}

pub(crate) fn run(all: &[NewField], run: &Run) -> Result<Done, String> {
    let schematic = run.schematic;
    let changes = |new: &&NewField| {
        new.symbols
            .iter()
            .any(|symbol| says(schematic, *symbol, &new.field) != Some(&new.to))
    };
    let new: Vec<&NewField> = all.iter().filter(changes).collect();
    if new.is_empty() {
        return Err("They say that already.".into());
    }
    let command = |new: &&NewField| Command::Set {
        items: new.symbols.clone(),
        to: Setting::Field {
            name: new.field.clone(),
            to: FieldSetting::Value(new.to.clone()),
        },
    };
    let said = new.iter().map(|new| match &*new.field {
        "Value" => format!("{} to {}", new.part, new.to),
        field => format!("{field} of {} to {}", new.part, new.to),
    });
    let said = format!("Set {}.", listed(said, 6));
    Ok(Done::on_sheets(new.iter().map(command).collect(), said))
}

fn says<'a>(schematic: &'a ecad_model::Schematic, symbol: SheetItem, field: &str) -> Option<&'a str> {
    let ecad_nets::Item::Symbol(at) = symbol.item else {
        return None;
    };
    let symbol = schematic.sheets.get(symbol.sheet as usize)?.symbols.get(at as usize)?;
    ecad_nets::property(&symbol.properties, field)
}
