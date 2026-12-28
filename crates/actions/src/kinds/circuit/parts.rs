//! New parts out of the libraries.

use std::{collections::BTreeSet, sync::Arc};

use ecad_arrange::{Join, NewPart};
use ecad_model::SymbolDef;
use ecad_parts::{SymbolEntry, footprints_for, read_symbol};
use serde_json::Value;

use crate::{given::Given, kinds::fields, names, words::listed};

const KNOWN: [&str; 6] = ["reference", "symbol", "value", "footprint", "fields", "group"];

/// The most parts in one go. A larger piece takes minutes to write down, and one fault in it costs all of them.
pub(super) const MOST: usize = 30;

/// The new parts, and what to say of the footprints that were chosen for them.
pub(super) fn read(given: &Given) -> Result<(Vec<NewPart>, Vec<String>), String> {
    let all = match &given.given["parts"] {
        Value::Null => return Ok((Vec::new(), Vec::new())),
        all => all.as_array().ok_or("parts has to be a list.")?,
    };
    if all.len() > MOST {
        return Err(format!(
            "{} parts are too many for one step. Draw a block at a time, with at most {MOST} new parts. Pins of parts \
             that are there can be joined in later steps.",
            all.len()
        ));
    }
    let taken = names::references(given.schematic);
    let mut parts: Vec<NewPart> = Vec::new();
    let mut chosen = Vec::new();
    for one in all {
        let part = part(given, one, &mut chosen)?;
        let is_flag = part.reference.starts_with('#');
        if !is_flag && (taken.contains(&*part.reference) || parts.iter().any(|other| other.reference == part.reference))
        {
            let free = free(&part.reference, &taken, &parts);
            return Err(format!("{} is taken. {free} is free.", part.reference));
        }
        parts.push(part);
    }
    let notes = match chosen.is_empty() {
        true => vec![],
        false => vec![format!("Footprints chosen, as none was given: {}", listed(chosen, 20))],
    };
    Ok((parts, notes))
}

fn part(given: &Given, one: &Value, chosen: &mut Vec<String>) -> Result<NewPart, String> {
    let keys = one
        .as_object()
        .ok_or("Each of parts has to have reference and symbol.")?;
    if let Some(key) = keys.keys().find(|key| !KNOWN.contains(&key.as_str())) {
        return Err(format!("A new part has no {key}. It takes {}.", KNOWN.join(", ")));
    }
    let text = |key: &str| match &one[key] {
        Value::Null => Ok(None),
        value => value
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{key} has to be a text.")),
    };
    let reference = text("reference")?.ok_or("Each new part needs reference, such as U1.")?;
    let id = text("symbol")?.ok_or_else(|| format!("{reference} needs symbol, the id of its symbol."))?;
    let (entry, def) = symbol(given, id)?;
    // The symbols of supplies and flags are numbered by themselves.
    let reference = if entry.is_power {
        format!("#FLG?{reference}")
    } else {
        reference.to_owned()
    };
    let mut footprint = text("footprint")?.map(str::to_owned);
    if let Some(footprint) = &footprint {
        fields::footprint(given, footprint)?;
    } else if entry.footprint.is_empty() && !entry.is_power {
        footprint = usual(given, entry);
        chosen.extend(footprint.iter().map(|footprint| format!("{reference} {footprint}")));
    }
    let more = one["fields"].as_object().into_iter().flatten();
    let more = more.filter_map(|(name, value)| Some((name.as_str().into(), value.as_str()?.into())));
    Ok(NewPart {
        value: text("value")?.map(Into::into),
        footprint: footprint.map(Into::into),
        fields: more.collect(),
        group: text("group")?.map(Into::into),
        ..NewPart::new(Arc::new(def), &reference)
    })
}

/// A symbol by its id, such as `Device:R`.
pub(in crate::kinds) fn symbol<'a>(given: &'a Given, id: &str) -> Result<(&'a SymbolEntry, SymbolDef), String> {
    let index = &given.libraries.search().index;
    let found = index.find_symbol(id).and_then(|place| index.symbol(place));
    let (library, entry) = found.ok_or_else(|| format!("There's no symbol {id}. Look for it with find_parts."))?;
    let def = read_symbol(library, entry).map_err(|why| format!("Couldn't read {id}. {why}"))?;
    Ok((entry, def))
}

/// The footprint that people mean when they don't name one.
fn usual(given: &Given, symbol: &SymbolEntry) -> Option<String> {
    let used: Vec<&str> = given.board.footprints.iter().map(|part| &*part.library).collect();
    footprints_for(&given.libraries.search().index, symbol, &used)
        .into_iter()
        .next()
}

/// The first number that no part has.
fn free(reference: &str, taken: &BTreeSet<&str>, new: &[NewPart]) -> String {
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    let is_free = |name: &String| !taken.contains(&**name) && new.iter().all(|part| *part.reference != **name);
    let mut all = (1..).map(|number| format!("{letters}{number}"));
    all.find(is_free).unwrap_or_default()
}

/// The symbols for nets that are supplies, and a ground and a supply for those that have none of their own.
pub(super) fn supplies(given: &Given, nets: &[Join]) -> Result<Vec<Arc<SymbolDef>>, String> {
    let index = &given.libraries.search().index;
    let named = nets.iter().filter_map(|net| net.name.as_deref());
    let named: BTreeSet<&str> = named.chain(["GND", "VCC"]).collect();
    let ids = named.into_iter().map(|name| format!("power:{name}"));
    let known = ids.filter(|id| index.find_symbol(id).is_some());
    known.map(|id| Ok(Arc::new(symbol(given, &id)?.1))).collect()
}
