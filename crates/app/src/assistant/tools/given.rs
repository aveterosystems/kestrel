//! Reading what a tool was given. What can't be used gets an answer that says what can.

use ecad_actions::names;
use ecad_model::{NetId, Symbol};
use serde_json::Value;

use super::Known;

/// A list of names, which may also have been given as one name.
pub(super) fn names(given: &Value, key: &str) -> Vec<String> {
    let one = |value: &Value| value.as_str().map(|name| name.trim().to_owned());
    let all = match &given[key] {
        Value::Array(all) => all.iter().filter_map(one).collect(),
        value => one(value).into_iter().collect::<Vec<_>>(),
    };
    all.into_iter().filter(|name| !name.is_empty()).collect()
}

/// A figure above zero.
pub(super) fn figure(given: &Value, key: &str) -> Result<Option<f64>, String> {
    match &given[key] {
        Value::Null => Ok(None),
        value => value
            .as_f64()
            .filter(|figure| *figure > 0. && figure.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{key} has to be a number above zero, and is {value}.")),
    }
}

impl Known {
    /// A part by its reference.
    pub(super) fn part(&self, name: &str) -> Result<usize, String> {
        names::part(&self.design.board, name)
    }

    /// The first symbol of a part, by its reference.
    pub(in crate::assistant) fn symbol(&self, name: &str) -> Option<&Symbol> {
        let design = &self.design;
        let (at, symbol) = *design.facts.symbols.get(name)?.first()?;
        let sheet = design.schematic.instances.get(at)?.sheet;
        design.schematic.sheets.get(sheet)?.symbols.get(symbol as usize)
    }

    /// A net by its short name or its whole one. Sheets can each have one of the same short name.
    pub(super) fn nets(&self, name: &str) -> Result<Vec<NetId>, String> {
        names::nets(&self.design.board, name)
    }

    /// The one net of a name.
    pub(super) fn net(&self, name: &str) -> Result<NetId, String> {
        names::net(&self.design.board, name)
    }
}
