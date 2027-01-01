//! What the `Sim.*` fields of a symbol say about its SPICE model, as KiCad 7 to 10 write them.
//!
//! [`Fields`] holds the fields of one part with their variables filled in. Where a resistor,
//! capacitor, inductor or source has none, `inferred` reads its model from its Value, as KiCad does.
//! `ratings` leaves off what a Value says after the value.
//! `legacy` turns the fields of KiCad 6 and early 7 into these first. `pairs` reads the lists in
//! `Sim.Params` and `Sim.Pins`.

mod inferred;
mod legacy;
mod pairs;
mod ratings;

pub(crate) use legacy::{Named, migrate};
pub(crate) use pairs::{params, pins};

/// The simulation fields of one part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    pub reference: String,
    pub value: String,
    /// `Sim.Device`, such as `R`, `V`, `NPN` or `SUBCKT`.
    pub device: String,
    /// `Sim.Type`, such as `SIN` or `GUMMELPOON`.
    pub kind: String,
    /// `Sim.Library`, as written.
    pub library: String,
    /// `Sim.Name`: the model or subcircuit in the library.
    pub name: String,
    /// `Sim.Params`.
    pub params: String,
    /// `Sim.Pins`.
    pub pins: String,
    /// `Sim.Enable` is not `0`.
    pub enabled: bool,
    /// Read from the Value, because the part had no model of its own.
    pub inferred: bool,
    /// The `Tolerance` field, such as `±1%`.
    pub tolerance: String,
}

/// The names of KiCad's fields.
pub const DEVICE: &str = "Sim.Device";
pub const KIND: &str = "Sim.Type";
pub const LIBRARY: &str = "Sim.Library";
pub const NAME: &str = "Sim.Name";
pub const PARAMS: &str = "Sim.Params";
pub const PINS: &str = "Sim.Pins";
pub const ENABLE: &str = "Sim.Enable";
/// Not KiCad's own, but how its libraries and most projects keep a part's tolerance.
pub const TOLERANCE: &str = "Tolerance";

/// The number a Value has for a resistor, capacitor, inductor or potentiometer, in SI notation.
pub(crate) fn passive_number(value: &str) -> Option<String> {
    inferred::passive_number(value).flatten()
}

impl Fields {
    /// The fields of a part from its reference and its fields by name, which have their variables
    /// filled in. `pins` are the numbers of the part's pins, lowest first, which a model read from
    /// the Value needs.
    pub fn read<'a>(reference: &str, field: impl Fn(&str) -> Option<&'a str>, pins: &[String]) -> Self {
        let text = |name: &str| field(name).unwrap_or("").to_owned();
        let enable = text(ENABLE);
        let mut fields = Self {
            reference: reference.to_owned(),
            value: text("Value"),
            device: text(DEVICE),
            kind: text(KIND),
            library: text(LIBRARY),
            name: text(NAME),
            params: text(PARAMS),
            pins: text(PINS),
            enabled: !enable.to_lowercase().starts_with(['n', 'f', '0']),
            inferred: false,
            tolerance: text(TOLERANCE),
        };
        inferred::infer(&mut fields, pins);
        fields
    }

    /// Whether the part says anything of a model, its Value aside.
    pub fn has_model(&self) -> bool {
        !(self.device.is_empty() && self.kind.is_empty() && self.library.is_empty())
    }

    /// The letters its reference starts with, which say what kind of part it is.
    pub(crate) fn prefix(&self) -> &str {
        let end = self
            .reference
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(self.reference.len());
        &self.reference[..end]
    }
}
