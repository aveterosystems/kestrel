//! What stands on a sheet beside its circuit: the notes of its blocks, and the lines of its title block.

use std::sync::Arc;

use ecad_edit::TitleLine;
use serde_json::{Value, json};

use crate::{given::Given, words::listed};

/// Texts by what they belong to.
pub(in crate::kinds) type Texts<To> = Vec<(To, Arc<str>)>;

/// The lines of the title block, by the names they are given by.
const LINES: [(&str, TitleLine); 5] = [
    ("title", TitleLine::Title),
    ("revision", TitleLine::Revision),
    ("date", TitleLine::Date),
    ("company", TitleLine::Company),
    ("comment", TitleLine::Comment(1)),
];

/// How the title block is given.
pub(in crate::kinds) fn title_takes() -> Value {
    let lines = listed(LINES.map(|line| line.0), LINES.len());
    json!({ "type": "object", "description": format!("Texts for {lines}.") })
}

/// Notes by the names of their groups.
pub(super) fn notes(given: &Given) -> Result<Texts<Arc<str>>, String> {
    by_name(given, "notes", "such as {\"3.3 V supply\": \"800 mA at most\"}")
}

/// Texts by the names of what they are about.
pub(in crate::kinds) fn by_name(given: &Given, key: &str, such: &str) -> Result<Texts<Arc<str>>, String> {
    let shape = format!("{key} has to be texts by name, {such}.");
    let texts = texts(&given.given[key], &shape)?;
    Ok(texts
        .into_iter()
        .map(|(name, text)| (name.into(), text.into()))
        .collect())
}

pub(in crate::kinds) fn title_block(given: &Given) -> Result<Texts<TitleLine>, String> {
    let known = listed(LINES.map(|line| line.0), LINES.len());
    let shape = format!("title_block takes texts for {known}.");
    let line = |(name, text): (&str, &str)| {
        let line = LINES.iter().find(|line| line.0 == name);
        let line = line.ok_or_else(|| format!("The title block has no {name}. It takes {known}."))?;
        Ok((line.1, text.trim().into()))
    };
    texts(&given.given["title_block"], &shape)?
        .into_iter()
        .map(line)
        .collect()
}

fn texts<'a>(value: &'a Value, shape: &str) -> Result<Vec<(&'a str, &'a str)>, String> {
    let all = match value {
        Value::Null => return Ok(Vec::new()),
        all => all.as_object().ok_or(shape)?,
    };
    let text = |(name, text): (&'a String, &'a Value)| Ok((name.as_str(), text.as_str().ok_or(shape)?));
    all.iter().map(text).collect()
}
