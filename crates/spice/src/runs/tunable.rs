//! The parts whose value a run can change, as KiCad's tuners allow: resistors, capacitors and
//! inductors, the wiper of a potentiometer, and DC sources.
//!
//! Ported from KiCad: eeschema/sim/sim_model_ideal.cpp, sim_model_r_pot.cpp and
//! sim_model_source.cpp, GetTunerParam and TunerCommand, and eeschema/widgets/tuner_slider.cpp.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use crate::model::Kind;
use crate::{Netlist, number};

/// One part that can be changed between runs, with its value in the netlist.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunable {
    /// Its reference on the schematic, such as `R1`.
    pub reference: String,
    /// Its name in the netlist, such as `R1` or `AR1`.
    element: String,
    pub value: f64,
    /// Such as `Ω`, or empty for the place of a wiper from 0 to 1.
    pub unit: &'static str,
    is_wiper: bool,
}

impl Tunable {
    /// The part of that reference, or why it can't be changed.
    pub fn find(netlist: &Netlist, reference: &str) -> Result<Self, String> {
        let reference = reference.trim();
        let element = netlist
            .elements
            .iter()
            .find(|e| e.reference.eq_ignore_ascii_case(reference));
        let element = element.ok_or_else(|| format!("{reference} isn't in the circuit."))?;
        let kind = element.model.kind.filter(|_| element.model.enabled);
        let only = || {
            format!(
                "{} can't be tuned. Only resistors, capacitors, inductors and DC sources can.",
                element.reference
            )
        };
        let (param, unit, is_wiper) = match kind.map(|k| (k.kind, k.device, k.field)) {
            Some((Kind::Ideal, device, _)) => (0, unit_of(device), false),
            Some((Kind::Potentiometer, ..)) => (1, "", true),
            Some((Kind::Source, device, "DC")) => (0, unit_of(device), false),
            _ => return Err(only()),
        };
        let param = element.model.params.get(param).ok_or_else(only)?;
        let taken = match param.taken() {
            "" => &param.default,
            taken => taken,
        };
        let value = number(taken).ok_or_else(|| {
            format!(
                "{}'s value isn't a number, so it can't be tuned: {taken}",
                element.reference
            )
        })?;
        Ok(Self {
            reference: element.reference.clone(),
            element: element.name(),
            value,
            unit,
            is_wiper,
        })
    }

    /// The ngspice command that sets it to `value` for the next run.
    pub fn alter(&self, value: f64) -> String {
        match self.is_wiper {
            true => format!("altermod @{}[position]={value:e}", self.element),
            false => format!("alter @{}={value:e}", self.element),
        }
    }

    /// Where a tuner of it goes from and to: the whole travel of a wiper, or else half its value
    /// to twice it.
    pub fn range(&self) -> [f64; 2] {
        match self.is_wiper {
            true => [0.0, 1.0],
            false => [self.value * 0.5, self.value * 2.0],
        }
    }

    /// Whether a value can be given to it: a wiper stays between its ends, and a resistor,
    /// capacitor or inductor above nothing.
    pub fn check(&self, value: f64) -> Result<(), String> {
        let reference = &self.reference;
        match (self.is_wiper, self.unit) {
            _ if !value.is_finite() => Err(format!("{reference} needs a number.")),
            (true, _) if !(0.0..=1.0).contains(&value) => Err(format!("{reference}'s wiper goes from 0 to 1.")),
            (false, "Ω" | "F" | "H") if value <= 0.0 => Err(format!("{reference} must be above 0.")),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
impl Tunable {
    /// A resistor of that value.
    pub(crate) fn for_test(reference: &str, value: f64) -> Self {
        Self {
            reference: reference.into(),
            element: reference.into(),
            value,
            unit: "Ω",
            is_wiper: false,
        }
    }
}

fn unit_of(device: &str) -> &'static str {
    match device {
        "R" => "Ω",
        "C" => "F",
        "L" => "H",
        "V" => "V",
        "I" => "A",
        _ => "",
    }
}
