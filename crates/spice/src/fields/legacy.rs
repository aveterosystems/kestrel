//! The fields older KiCad kept models in, read as the `Sim.*` fields of today.
//!
//! Ported from KiCad: eeschema/sim/sim_model.cpp, SIM_MODEL::MigrateSimModel, and
//! eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp, which reads `Spice_Netlist_Enabled`.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright (C) 2022 CERN
//! Copyright (C) 2020 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! KiCad 6 wrote `Spice_Primitive`, `Spice_Model`, `Spice_Node_Sequence`, `Spice_Lib_File` and
//! `Spice_Netlist_Enabled`. During 7.0 there were `Sim_Device`, `Sim_Type`, `Sim_Pins` and
//! `Sim_Params`, and potentiometers and random sources wrote what KiCad 8 changed.

use super::{DEVICE, ENABLE, KIND, LIBRARY, NAME, PARAMS, PINS};
use crate::model::kinds::{Kind, TYPES};
use crate::model::{Libraries, build, sources};
use crate::value::from_spice;

/// The fields of one part by name, as written.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Named(pub Vec<(String, String)>);

const PRIMITIVE: &str = "Spice_Primitive";
const MODEL: &str = "Spice_Model";
const NODE_SEQUENCE: &str = "Spice_Node_Sequence";
const NETLIST_ENABLED: &str = "Spice_Netlist_Enabled";
const LIBRARY_FILE: &str = "Spice_Lib_File";

/// Turns the older fields of a part into those KiCad writes now. `pins` are the numbers of the
/// part's pins in natural order; `libraries` find the models that `Spice_Lib_File` names.
pub(crate) fn migrate(fields: &mut Named, reference: &str, pins: &[String], libraries: &mut Libraries) {
    // KiCad reads this one as it loads the file, so it is gone before the rest is migrated.
    if fields.take(NETLIST_ENABLED).is_some_and(|enabled| enabled == "N") {
        fields.set(ENABLE, "0");
    }
    let prefix: String = reference.chars().take_while(|c| c.is_alphabetic()).collect();
    if [DEVICE, KIND, PINS, PARAMS]
        .iter()
        .any(|name| fields.get(name).is_some())
    {
        current(fields);
    } else if [PRIMITIVE, NODE_SEQUENCE, MODEL, LIBRARY_FILE]
        .iter()
        .any(|name| fields.get(name).is_some())
    {
        kicad_six(fields, &prefix, pins, libraries);
    } else {
        early_seven(fields, &prefix, pins);
    }
}

impl Named {
    /// The text of a field.
    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|f| f.0 == name).map(|f| &*f.1)
    }

    fn take(&mut self, name: &str) -> Option<String> {
        let at = self.0.iter().position(|f| f.0 == name)?;
        Some(self.0.remove(at).1)
    }

    fn set(&mut self, name: &str, text: &str) {
        match self.0.iter_mut().find(|f| f.0 == name) {
            Some(field) => field.1 = text.to_owned(),
            None => self.0.push((name.to_owned(), text.to_owned())),
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        if let Some(field) = self.0.iter_mut().find(|f| f.0 == from) {
            field.0 = to.to_owned();
        }
    }
}

/// The fixes KiCad 8 made to fields of 7.0: potentiometer pins, random sources and mutual inductance.
fn current(fields: &mut Named) {
    let mut kind = fields.get(KIND).unwrap_or("").to_uppercase();
    if kind == "POT"
        && let Some(pins) = fields.get(PINS)
    {
        let pins = pins.replace("=+", "=r1").replace("=-", "=r0");
        fields.set(PINS, &pins);
    }
    if kind.starts_with("RAND") {
        if kind.contains("NORMAL") {
            kind = kind.replace("NORMAL", "GAUSSIAN");
            fields.set(KIND, &kind);
        }
        if let Some(params) = fields.get(PARAMS) {
            let lower = params.to_lowercase();
            let count = ["min=0 ", "max=0 ", "dt="]
                .iter()
                .map(|w| lower.matches(w).count())
                .sum::<usize>();
            if count > 0 {
                let fixed = lower.replace("min=0 ", "").replace("max=0 ", "").replace("dt=", "ts=");
                fields.set(PARAMS, &fixed);
            }
        }
    }
    if kind == "MUTUAL" {
        fields.take(KIND);
        fields.set(DEVICE, "K");
    }
}

/// `Sim_Device`, `Sim_Type` and `Sim_Params` renamed, and `Sim_Pins` from a list of places to pairs.
fn early_seven(fields: &mut Named, prefix: &str, pins: &[String]) {
    fields.rename("Sim_Type", KIND);
    fields.rename("Sim_Device", DEVICE);
    if let Some(legacy) = fields.take("Sim_Pins") {
        let mut places: Vec<&str> = legacy.split(' ').collect();
        if places.last() == Some(&"") {
            places.pop();
        }
        let passive = prefix.starts_with(['R', 'L', 'C']);
        let map = match pins {
            [first, second] if passive && places.len() == 2 && places[0] == "2" => format!("{first}=- {second}=+"),
            [first, second] if passive && places.len() == 2 => format!("{first}=+ {second}=-"),
            _ => pair_up(pins, &places),
        };
        fields.set(PINS, &map);
    }
    fields.rename("Sim_Params", PARAMS);
}

/// What KiCad 6 wrote: the element letter, the model or source, its library and its pins.
fn kicad_six(fields: &mut Named, prefix: &str, pins: &[String], libraries: &mut Libraries) {
    let (model, from_value) = match fields.take(MODEL) {
        Some(model) => (model, false),
        None => (fields.get("Value").unwrap_or("").to_owned(), true),
    };
    let mut six = Six {
        device: fields.take(PRIMITIVE).unwrap_or_default().trim().to_owned(),
        pin_map: fields.take(NODE_SEQUENCE).map_or(String::new(), |s| node_sequence(&s)),
        model: without_meg(&model).trim().to_owned(),
        library: fields.take(LIBRARY_FILE).unwrap_or_default().trim().to_owned(),
        from_value,
    };
    let device = six.device.clone();
    let ideal = ["R", "L", "C", "V", "I"].contains(&&*device) && prefix.starts_with(&*device);
    if !six.library.is_empty() {
        if from_library(fields, &mut six, pins, libraries) {
            return;
        }
    } else if ideal && from_value {
        // The reference and the Value say it all, as KiCad infers today.
        if !six.pin_map.is_empty() {
            fields.set(PINS, &six.pin_map);
        }
        return;
    } else if (device == "V" || device == "I")
        && let Some(source) = source_function(&device, &six.model)
    {
        return built_in_source(fields, six, source, pins);
    }
    raw_spice(fields, six, pins);
}

/// The fields of one part as KiCad 6 wrote them, `Spice_Netlist_Enabled` aside.
struct Six {
    device: String,
    model: String,
    library: String,
    /// The model is the Value, as no `Spice_Model` was written.
    from_value: bool,
    /// `Sim.Pins` from `Spice_Node_Sequence`.
    pin_map: String,
}

/// A model of the library, when it is found there. Otherwise its name alone is passed on.
fn from_library(fields: &mut Named, six: &mut Six, pins: &[String], libraries: &mut Libraries) -> bool {
    let (name, line_params) = six.model.split_once(' ').unwrap_or((&six.model, ""));
    let (name, line_params) = (name.to_owned(), line_params.to_owned());
    let found = library_pins(&six.library, &name, pins, libraries);
    if six.pin_map.is_empty() {
        six.pin_map = found.as_ref().map_or(String::new(), |names| pair_up(pins, names));
    }
    if found.is_none() {
        six.model = name;
        return false;
    }
    fields.set(LIBRARY, &six.library);
    fields.set(NAME, &name);
    if !line_params.is_empty() {
        fields.set(PARAMS, &line_params);
    }
    if six.from_value {
        fields.set("Value", &name);
    }
    set_pins(fields, pins, std::mem::take(&mut six.pin_map));
    true
}

/// A source of KiCad's own, from its function in SPICE.
fn built_in_source(fields: &mut Named, six: Six, source: Source, pins: &[String]) {
    fields.set(DEVICE, &six.device);
    fields.set(KIND, source.kind);
    match source.params {
        Some(params) if !params.is_empty() => {
            fields.set(PARAMS, &params);
            if six.from_value {
                fields.set("Value", &params);
            }
        }
        Some(_) => {}
        None => fields.set("Value", &source.value),
    }
    let pin_map = if six.pin_map.is_empty() {
        pair_up(pins, &["+", "-"])
    } else {
        six.pin_map
    };
    set_pins(fields, pins, pin_map);
}

/// What can't be read is passed on to ngspice as it is, as KiCad does.
fn raw_spice(fields: &mut Named, six: Six, pins: &[String]) {
    let params = if six.device.is_empty() && six.library.is_empty() {
        six.model
    } else {
        format!(
            "type=\"{}\" model=\"{}\" lib=\"{}\"",
            six.device, six.model, six.library
        )
    };
    fields.set(DEVICE, "SPICE");
    fields.set(PARAMS, &params);
    if six.from_value {
        fields.set("Value", &params);
    }
    set_pins(fields, pins, six.pin_map);
}

/// A source KiCad has a model of, from its function in SPICE.
struct Source {
    kind: &'static str,
    /// `Sim.Params`, or `None` for a DC source of one value, which goes in the Value.
    params: Option<String>,
    value: String,
}

/// `sin(0 1 60)` or `sin 0 1 60` as a built-in source. `None` when no source has that function,
/// or it is given more values than the source has parameters.
fn source_function(device: &str, model: &str) -> Option<Source> {
    let mut words = model.split(['(', ')', ' ']).filter(|w| !w.is_empty());
    let function = words.next()?.to_uppercase();
    let kind = TYPES
        .iter()
        .find(|t| t.kind == Kind::Source && t.device == device && t.function == function)?;
    let values: Vec<&str> = words.collect();
    if function == "DC" && values.len() == 1 {
        return Some(Source {
            kind: kind.field,
            params: None,
            value: values[0].to_owned(),
        });
    }
    let mut params = sources::params(kind.field, device == "V");
    if values.len() > params.len() {
        return None;
    }
    for (at, value) in values.iter().enumerate() {
        sources::set(&mut params, at, &from_spice(value));
    }
    let written: Vec<String> = params
        .iter()
        .filter(|p| !p.value.is_empty())
        .map(|p| format!("{}=\"{}\"", p.name, p.value.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    Some(Source {
        kind: kind.field,
        params: Some(written.join(" ")),
        value: String::new(),
    })
}

/// The names of the pins of a library's model, or `None` when it can't be found there.
fn library_pins(library: &str, name: &str, pins: &[String], libraries: &mut Libraries) -> Option<Vec<String>> {
    let wanted = super::Fields {
        library: library.to_owned(),
        name: name.to_owned(),
        enabled: true,
        ..Default::default()
    };
    let mut problems = vec![];
    let model = build(&wanted, pins, libraries, &mut problems);
    problems
        .is_empty()
        .then(|| model.pins.into_iter().map(|p| p.name).collect())
}

/// `1 2 3` as `1=1 2=2 3=3`: the symbol's pin on each model pin in turn.
fn node_sequence(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut words: Vec<&str> = text.split(['{', ':', ',', ';', ' ']).collect();
    if words.last() == Some(&"") {
        words.pop();
    }
    let pairs = words.iter().enumerate();
    let pairs = pairs.map(|(at, word)| format!("{}={}", leading_number(word), at + 1));
    pairs.collect::<Vec<_>>().join(" ")
}

/// The number a word starts with, as C's `strtol` reads it, or 0.
fn leading_number(word: &str) -> i64 {
    let word = word.trim_start();
    let sign_end = usize::from(word.starts_with(['+', '-']));
    let digits_end = word[sign_end..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(word.len(), |at| at + sign_end);
    word[..digits_end].parse().unwrap_or(0)
}

/// The symbol's pins on the model's in turn, as far as both go.
fn pair_up(pins: &[String], names: &[impl AsRef<str>]) -> String {
    let pairs = pins
        .iter()
        .zip(names)
        .map(|(pin, name)| format!("{pin}={}", name.as_ref()));
    pairs.collect::<Vec<_>>().join(" ")
}

/// `Sim.Pins` from the pin map, or else every pin of the symbol on the model's by its place.
fn set_pins(fields: &mut Named, pins: &[String], pin_map: String) {
    let map = if pin_map.is_empty() {
        let places: Vec<String> = (1..=pins.len()).map(|at| at.to_string()).collect();
        pair_up(pins, &places)
    } else {
        pin_map
    };
    if !map.is_empty() {
        fields.set(PINS, &map);
    }
}

/// `10Meg` as `10M`, as the fields of today write mega. `Meg` alone, `meg` and `Megohm` stay.
fn without_meg(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    let lower = |c: Option<&char>| c.is_some_and(char::is_ascii_lowercase);
    while at < chars.len() {
        let matches = at + 1 < chars.len()
            && !chars[at].is_ascii_lowercase()
            && chars[at + 1] == 'M'
            && matches!(chars.get(at + 2), Some('e' | 'E'))
            && matches!(chars.get(at + 3), Some('g' | 'G'))
            && !lower(chars.get(at + 4));
        if matches {
            out.push(chars[at]);
            out.push('M');
            // The character after `Meg` is part of the match, so it can't start the next one.
            out.extend(chars.get(at + 4));
            at += 5;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests;
