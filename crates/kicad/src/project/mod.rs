//! The settings a board takes from the `.kicad_pro` file next to it: what it says about nets, and limits.
//!
//! - this file: what is in the project file
//! - [`net_settings`]: the classes, what is in them, and the colours of nets, and [`write`]: writing them back
//! - [`wire_hops`]: how wires cross on its sheets
//! - [`limits`]: the limits, read and written, and [`rules`]: both together, as a board has them

mod limits;
mod net_settings;
mod rules;
#[cfg(test)]
mod tests;
mod wire_hops;
mod write;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ecad_model::{BusAlias, Limits, NetSettings, Nm, Variant, WireHops};
use serde_json::Value;

use crate::Error;
use crate::format::clamp_mm;
use crate::json_text::JsonText;
use crate::save::write_over;

pub use rules::ProjectRules;
pub use wire_hops::{load_wire_hops, wire_hops_text};

#[derive(Debug, Default)]
pub(crate) struct Project {
    pub nets: NetSettings,
    pub limits: Limits,
    pub bus_aliases: Vec<BusAlias>,
    /// What `${NAME}` stands for, with the names of the files.
    pub variables: HashMap<Arc<str>, Arc<str>>,
    pub variants: Vec<Variant>,
    pub wire_hops: WireHops,
}

fn length(of: &Value, key: &str) -> Option<Nm> {
    of.get(key)?.as_f64().map(clamp_mm)
}

fn millimetres(length: Nm) -> Value {
    Value::from(length as f64 / 1e6)
}

fn list<'a>(of: &'a Value, key: &str) -> &'a [Value] {
    of.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn words(of: &Value) -> Vec<Arc<str>> {
    match of {
        Value::String(one) if !one.is_empty() => vec![one.as_str().into()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).map(Arc::from).collect(),
        _ => Vec::new(),
    }
}

impl Project {
    /// `None` when there is no such file.
    pub fn read(path: &Path) -> Result<Option<Self>, Error> {
        let text = match std::fs::read(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::file(path, e)),
        };
        let json: Value = serde_json::from_slice(&text).map_err(|e| Error::file(path, e.into()))?;
        let mut project = Self::new(&json);
        if let Some(name) = path.file_stem() {
            let name = name.to_string_lossy();
            project.variables.insert("PROJECTNAME".into(), name.into());
        }
        Ok(Some(project))
    }

    fn new(json: &Value) -> Self {
        let mut project = Self {
            nets: net_settings::read(&json["net_settings"]),
            limits: limits::read(&json["board"]["design_settings"]),
            variants: crate::variants::project_variants(json),
            wire_hops: wire_hops::read(json),
            ..Default::default()
        };
        for (name, members) in json["schematic"]["bus_aliases"].as_object().into_iter().flatten() {
            project.bus_aliases.push(BusAlias {
                name: name.as_str().into(),
                members: words(members),
            });
        }
        for (name, value) in json["text_variables"].as_object().into_iter().flatten() {
            if let Some(value) = value.as_str() {
                project.variables.insert(name.as_str().into(), value.into());
            }
        }
        project
    }
}

/// Writes the text of a project file, as [`ProjectRules::text`] and [`check_settings_text`](crate::check_settings_text)
/// give it.
pub fn write_project_text(path: &Path, text: &str) -> Result<(), Error> {
    write_over(path, text.as_bytes())
}

/// The text of a project file, to be changed in place. `None` when there is no such file.
pub(crate) fn open_project(path: &Path) -> Result<Option<JsonText>, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::file(path, e)),
    };
    let text = JsonText::new(text).map_err(|e| Error::file(path, e.into()))?;
    if text.is_object() {
        Ok(Some(text))
    } else {
        Err(Error::Edit("the project file isn't in KiCad's format"))
    }
}
