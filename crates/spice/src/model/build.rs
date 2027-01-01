//! The model of a part from its fields, and from the library they name.
//!
//! Ported from KiCad: eeschema/sim/sim_lib_mgr.cpp, SIM_LIB_MGR::CreateModel, and
//! eeschema/sim/sim_model.cpp, SIM_MODEL::Create and ReadDataFields.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::instance_params::FAMILIES;
use super::kinds::{self, Kind, Type};
use super::{Model, Param, Pin, Raw, sources};
use crate::fields::{self, Fields};
use crate::library::{Definition, DefinitionKind, Library, ModelKind, Project};

/// The libraries read so far, by file. Each is read once for a whole netlist.
#[derive(Debug, Default)]
pub struct Libraries {
    pub project: Project,
    pub read: BTreeMap<PathBuf, Result<Library, String>>,
}

impl Libraries {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            read: BTreeMap::new(),
        }
    }

    /// The files that could be read, in the order of their paths, as KiCad includes them.
    pub fn included(&self) -> impl Iterator<Item = &PathBuf> {
        self.read.iter().filter(|(_, l)| l.is_ok()).map(|(p, _)| p)
    }

    fn library(&mut self, written: &str) -> Result<(PathBuf, &Library), String> {
        let path = self
            .project
            .library(written)
            .map_err(|at| format!("Simulation library not found: {at}. Check Sim.Library."))?;
        let read = self.read.entry(path.clone()).or_insert_with(|| {
            Library::read(&path).map_err(|e| format!("Couldn't read the simulation library {}: {e}.", path.display()))
        });
        read.as_ref().map(|l| (path, l)).map_err(Clone::clone)
    }
}

/// The model of a part. `pins` are the numbers of the symbol's pins, in natural order. What is
/// wrong with it goes to `problems`.
pub fn build(fields: &Fields, pins: &[String], libraries: &mut Libraries, problems: &mut Vec<String>) -> Model {
    // shortcut: IBIS files aren't read, so their parts can't be simulated; port sim_library_ibis.cpp to read them.
    let is_ibis = fields.device.eq_ignore_ascii_case("IBIS");
    let mut model = if fields.library.is_empty() || is_ibis {
        built_in(fields, pins, problems)
    } else {
        from_library(fields, pins, libraries, problems)
    };
    model.enabled = fields.enabled;
    model
}

fn built_in(fields: &Fields, pins: &[String], problems: &mut Vec<String>) -> Model {
    let kind = kind_of(fields, problems);
    if kind.is_some_and(|k| k.kind == Kind::Raw) {
        return raw(fields, fields.params.clone(), problems);
    }
    let mut model = of_kind(kind, pins);
    // A part with no model, or one that isn't read, has no pins or parameters to read.
    if kind.is_none_or(|k| k.kind == Kind::Ibis) {
        return model;
    }
    if let Err(problem) = read_pins(&mut model, &fields.pins, false) {
        problems.push(problem);
        return model;
    }
    match read_params(&mut model, &fields.params) {
        Ok(()) => {
            primary_from_value(&mut model, &fields.value);
            model
        }
        // As KiCad does, SPICE that this program cannot read is passed on to ngspice.
        Err(_) => {
            let text = if fields.params.is_empty() {
                fields.value.clone()
            } else {
                fields.params.clone()
            };
            raw(fields, format!("model=\"{}\"", text.replace('"', "\\\"")), problems)
        }
    }
}

fn from_library(fields: &Fields, pins: &[String], libraries: &mut Libraries, problems: &mut Vec<String>) -> Model {
    let found = match libraries.library(&fields.library) {
        Ok((path, library)) => {
            let definition = find(fields, &path, library, problems);
            Some((path, definition.map(|d| (d.clone(), library.model_kind(d)))))
        }
        Err(problem) => {
            problems.push(problem);
            None
        }
    };
    let (include, definition) = match found {
        Some((path, definition)) => (Some(path), definition),
        None => (None, None),
    };
    let mut model = match &definition {
        Some((definition, kind)) => on_base(definition, kind.as_ref(), pins),
        None => of_kind(kind_of(fields, problems), pins),
    };
    // A model whose library or kind is unknown takes its pins as `Sim.Pins` names them.
    let takes_any = !model.has_base || model.kind.is_none();
    model.base_name = fields.name.clone();
    model.include = include;
    let read = read_pins(&mut model, &fields.pins, takes_any).and_then(|()| read_params(&mut model, &fields.params));
    if let Err(problem) = read {
        problems.push(problem);
    }
    model
}

fn find<'a>(
    fields: &Fields,
    path: &std::path::Path,
    library: &'a Library,
    problems: &mut Vec<String>,
) -> Option<&'a Definition> {
    if fields.name.is_empty() {
        problems.push(format!("No model named. Fill in {}.", fields::NAME));
        return None;
    }
    let found = library.find(&fields.name);
    if found.is_none() {
        problems.push(format!(
            "No model {} in {}. Check {}.",
            fields.name,
            path.display(),
            fields::NAME
        ));
    }
    found
}

/// The kind the fields name. Naming one that does not exist is a problem; naming none is not.
fn kind_of(fields: &Fields, problems: &mut Vec<String>) -> Option<&'static Type> {
    let kind = (!fields.device.is_empty())
        .then(|| kinds::from_fields(&fields.device, &fields.kind))
        .flatten();
    if kind.is_none() && !fields.kind.is_empty() {
        problems.push(format!(
            "Sim.Device and Sim.Type name no model: {} {}.",
            fields.device, fields.kind
        ));
    }
    kind
}

/// A model of a kind with its own parameters, its pins on the symbol's pins in order.
fn of_kind(kind: Option<&'static Type>, symbol_pins: &[String]) -> Model {
    let mut model = Model::none();
    model.kind = kind;
    let Some(kind) = kind else { return model };
    let (names, params) = pins_and_params(kind);
    model.params = params;
    model.pins = default_pins(&names, symbol_pins);
    model
}

/// A model on one of a library, as the library has it.
fn on_base(definition: &Definition, kind: Option<&ModelKind>, symbol_pins: &[String]) -> Model {
    let mut model = Model::none();
    model.has_base = true;
    match &definition.kind {
        DefinitionKind::Subcircuit { pins, params } => {
            model.kind = kinds::from_fields("SUBCKT", "");
            let numbered = pins.iter().enumerate();
            model.pins = numbered
                .map(|(at, name)| Pin {
                    name: name.clone(),
                    symbol_pin: (at + 1).to_string(),
                })
                .collect();
            model.params = params.iter().map(|(name, default)| instance(name, default)).collect();
        }
        DefinitionKind::Model { params, .. } | DefinitionKind::Like { params, .. } => {
            let found = kind.cloned().unwrap_or_default();
            model.kind = kinds::from_model(&found.kind, &found.level, &found.version);
            if let Some(found) = model.kind {
                let (names, own) = pins_and_params(found);
                model.pins = default_pins(&names, symbol_pins);
                model.params = own;
            }
            for (name, value) in params.iter().filter(|(name, _)| !is_type_word(name)) {
                let at = model_param_at(&mut model, name);
                model.params[at].base = value.clone();
            }
        }
    }
    model
}

/// The pins and parameters every model of a kind has.
fn pins_and_params(kind: &Type) -> (Vec<&'static str>, Vec<Param>) {
    let two = vec!["+", "-"];
    match kind.kind {
        Kind::Ideal | Kind::Behavioural => (two, vec![Param::new(&kind.device.to_lowercase(), "")]),
        Kind::Source => (two, sources::params(kind.field, kind.device == "V")),
        Kind::Controlled => {
            let by_voltage = ["E", "G"].contains(&kind.device);
            let names = if by_voltage { vec!["+", "-", "C+", "C-"] } else { two };
            (names, sources::controlled_params(!by_voltage))
        }
        Kind::Line => (vec!["1+", "1-", "2+", "2-"], vec![]),
        Kind::Switch => {
            let mut ic = Param::new("ic", if kind.field == "V" { "none" } else { "1" });
            ic.instance = true;
            (vec!["ctrl+", "ctrl-", "no+", "no-"], vec![ic])
        }
        Kind::Potentiometer => (
            vec!["r0", "wiper", "r1"],
            vec![Param::new("r", ""), Param::new("pos", "0.5")],
        ),
        Kind::Ngspice(family) => {
            let found = FAMILIES.iter().find(|f| f.name == family);
            let pins = found.map_or(vec![], |f| f.pins.to_vec());
            let params = found
                .map_or(&[][..], |f| f.instance)
                .iter()
                .map(|name| instance(name, ""))
                .collect();
            (pins, params)
        }
        Kind::Mutual | Kind::Subcircuit | Kind::Xspice | Kind::Ibis | Kind::Raw => (vec![], vec![]),
    }
}

fn instance(name: &str, default: &str) -> Param {
    let mut param = Param::new(name, default);
    param.instance = true;
    param
}

/// Model pins on the symbol's pins in order. A pin in angle brackets may be left out.
fn default_pins(names: &[&str], symbol_pins: &[String]) -> Vec<Pin> {
    let numbered = names.iter().enumerate();
    let kept = numbered.filter(|(at, name)| *at < symbol_pins.len() || !name.starts_with('<'));
    kept.map(|(at, name)| Pin {
        name: name.to_string(),
        symbol_pin: symbol_pins.get(at).cloned().unwrap_or_default(),
    })
    .collect()
}

/// Puts the symbol's pins on the model's as `Sim.Pins` says. A model pin may be named by its
/// place, counting from one. With `takes_any`, a pin the model does not have is added.
fn read_pins(model: &mut Model, text: &str, takes_any: bool) -> Result<(), String> {
    let pairs = fields::pins(text).ok_or("Sim.Pins field:1:1: expected end of string")?;
    for (number, name) in pairs {
        if let Some(pin) = model.pins.iter_mut().find(|p| p.name == name) {
            pin.symbol_pin = number;
            continue;
        }
        let place: usize = name.parse().unwrap_or(0);
        match model.pins.get_mut(place.wrapping_sub(1)) {
            Some(pin) => pin.symbol_pin = number,
            None if takes_any => model.pins.push(Pin {
                name,
                symbol_pin: number,
            }),
            None => return Err(format!("Sim.Pins names pin {name}, which the model hasn't got.")),
        }
    }
    Ok(())
}

/// Sets the parameters `Sim.Params` gives. A name the model does not have is an error, except
/// for ngspice devices and those of a library, whose own parameters are not all listed here.
fn read_params(model: &mut Model, text: &str) -> Result<(), String> {
    let pairs = fields::params(text).ok_or_else(|| format!("Couldn't read Sim.Params: {text}"))?;
    let is_source = model.kind.is_some_and(|k| k.kind == Kind::Source);
    let open = model
        .kind
        .is_none_or(|k| matches!(k.kind, Kind::Ngspice(_) | Kind::Switch | Kind::Line));
    for (name, value) in pairs {
        let at = match model.params.iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
            Some(at) => at,
            None if open || model.has_base && !is_subcircuit(model) => param_at(model, &name),
            None => return Err(format!("Sim.Params sets {name}, which the model hasn't got.")),
        };
        if is_source {
            sources::set(&mut model.params, at, &value);
        } else {
            model.params[at].value = value;
        }
    }
    Ok(())
}

/// A resistor, capacitor, inductor or potentiometer whose `Sim.Params` lack its value takes it
/// from its Value, when that is a number.
fn primary_from_value(model: &mut Model, value: &str) {
    let has_primary = model
        .kind
        .is_some_and(|k| matches!(k.kind, Kind::Ideal | Kind::Potentiometer));
    let Some(first) = model.params.first_mut().filter(|p| has_primary && p.value.is_empty()) else {
        return;
    };
    let value = value.trim();
    if crate::value::is_si_number(value) {
        first.value = value.to_owned();
    } else if let Some(number) = fields::passive_number(value) {
        first.value = number;
    }
}

fn is_subcircuit(model: &Model) -> bool {
    model.kind.is_some_and(|k| k.kind == Kind::Subcircuit)
}

/// `level` and `version` are part of a model's type, not parameters.
fn is_type_word(name: &str) -> bool {
    name.eq_ignore_ascii_case("level") || name.eq_ignore_ascii_case("version")
}

/// The place of a parameter of a `.model` line, never an instance one, which is added if the model
/// has none of that name. KiCad marks those that share a name with an instance one with `_`.
fn model_param_at(model: &mut Model, name: &str) -> usize {
    let lower = name.to_lowercase();
    let marked = format!("{lower}_");
    let found = model
        .params
        .iter()
        .position(|p| !p.instance && [&lower, &marked].contains(&&p.name.to_lowercase()));
    found.unwrap_or_else(|| {
        model.params.push(Param::new(name, ""));
        model.params.len() - 1
    })
}

/// The place of a parameter, which is added if the model has none of that name.
fn param_at(model: &mut Model, name: &str) -> usize {
    let lower = name.to_lowercase();
    if let Some(at) = model.params.iter().position(|p| p.name.to_lowercase() == lower) {
        return at;
    }
    model.params.push(Param::new(name, ""));
    model.params.len() - 1
}

/// SPICE written into the fields: `type=X model="opamp" lib="parts.lib"`.
fn raw(fields: &Fields, params: String, problems: &mut Vec<String>) -> Model {
    let mut model = Model::none();
    let pairs = fields::params(&params).unwrap_or_default();
    let get = |name: &str| {
        pairs
            .iter()
            .find(|p| p.0.eq_ignore_ascii_case(name))
            .map_or("", |p| &p.1)
            .to_owned()
    };
    model.raw = Some(Raw {
        letter: get("type"),
        text: get("model"),
        library: get("lib"),
    });
    for (number, name) in fields::pins(&fields.pins).unwrap_or_default() {
        let place: usize = name.parse().unwrap_or(0);
        if place == 0 {
            continue;
        }
        while model.pins.len() < place {
            let name = (model.pins.len() + 1).to_string();
            model.pins.push(Pin {
                name,
                symbol_pin: String::new(),
            });
        }
        model.pins[place - 1].symbol_pin = number;
    }
    if fields::pins(&fields.pins).is_none() {
        problems.push(String::from("Couldn't read Sim.Pins. Write it as 1=+ 2=-."));
    }
    model
}
