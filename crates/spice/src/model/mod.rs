//! The SPICE model of one part, and the lines it writes into a netlist.
//!
//! Ported from KiCad: eeschema/sim/sim_model.cpp, sim_lib_mgr.cpp and the SIM_MODEL kinds they
//! make, which decide the model of a symbol from its fields and libraries.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! - `kinds`: every kind of model, by the fields that name it.
//! - `build`: a [`Model`] from the fields of a part and its library.
//! - `sources`: the parameters and lines of voltage and current sources.
//! - `lines`: the `.model` line and the element line of a model.
//! - `instance_params`: which parameters of an ngspice device go on its own line.

mod build;
mod instance_params;
pub mod kinds;
mod lines;
pub(crate) mod sources;

pub use build::{Libraries, build};
pub use kinds::{Kind, Type};
pub use lines::Element;

use std::path::PathBuf;

/// What a part is to the simulator.
#[derive(Clone, Debug)]
pub struct Model {
    /// `None` when nothing says what it is: KiCad writes its reference alone then.
    pub kind: Option<&'static Type>,
    /// The pins of the model in its order, each with the number of the symbol's pin on it. A pin
    /// without a number joins nothing.
    pub pins: Vec<Pin>,
    pub params: Vec<Param>,
    /// The name of the model or subcircuit in its library; empty for a built-in one.
    pub base_name: String,
    /// It stands on a model of a library.
    pub has_base: bool,
    /// For SPICE written in the fields: the element letter, and what follows the pins.
    pub raw: Option<Raw>,
    /// The library to include.
    pub include: Option<PathBuf>,
    /// `Sim.Enable` is not `0`.
    pub enabled: bool,
}

/// A pin of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub name: String,
    /// Empty when no pin of the symbol is on it.
    pub symbol_pin: String,
}

/// A parameter of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    /// As in `Sim.Params`, in SI notation. Empty when not given.
    pub value: String,
    /// What the library's model has.
    pub base: String,
    pub default: String,
    /// Written on the element's line, not on the `.model` line.
    pub instance: bool,
}

/// SPICE written straight into the fields, `Sim.Device` being `SPICE`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    /// The element letter, such as `X`.
    pub letter: String,
    /// What follows the pins.
    pub text: String,
    /// A library to include, as written.
    pub library: String,
}

impl Param {
    pub(crate) fn new(name: &str, default: &str) -> Self {
        Self {
            name: name.into(),
            value: String::new(),
            base: String::new(),
            default: default.into(),
            instance: false,
        }
    }

    /// What the model takes: its own value, or else the library's.
    pub fn taken(&self) -> &str {
        if self.value.is_empty() { &self.base } else { &self.value }
    }
}

impl Model {
    /// A model that nothing describes.
    pub(crate) fn none() -> Self {
        Self {
            kind: None,
            pins: vec![],
            params: vec![],
            base_name: String::new(),
            has_base: false,
            raw: None,
            include: None,
            enabled: true,
        }
    }

    /// Whether ngspice can simulate it: something says what it is, and it is of a kind this
    /// program writes.
    pub fn is_usable(&self) -> bool {
        self.raw.is_some()
            || self
                .kind
                .is_some_and(|k| !matches!(k.kind, Kind::Mutual | Kind::Xspice | Kind::Ibis))
    }

    /// The parameter by its name, without regard to case.
    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    fn prefix(&self) -> &str {
        match &self.raw {
            Some(raw) => &raw.letter,
            None => self.kind.map_or("", |k| k.prefix),
        }
    }
}
