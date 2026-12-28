//! Which nets are supplies and which are grounds, by their names, and the symbols they get.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{is_ground, volts};

use super::NetKind;
use crate::symbols::Flag;

/// Names of supplies that say no voltage, as the `power` library of KiCad has them. What follows may be a digit or
/// the letter of a domain.
const SUPPLIES: [&str; 12] = [
    "VCC", "VDD", "VEE", "VBUS", "VBAT", "VAA", "VSYS", "VPP", "VDC", "+BATT", "-BATT", "VMOT",
];

/// Words that make a name with a voltage in it a signal: `VBAT_SENSE`, `3V3_EN`.
// shortcut: a guess from the name alone, let the request say so once someone names a supply otherwise.
const SIGNALS: [&str; 20] = [
    "EN", "PG", "FB", "SENSE", "SNS", "SEL", "OK", "GOOD", "DET", "SW", "LX", "PH", "PHASE", "BOOT", "BST", "MODE",
    "COMP", "ON", "FLT", "ILIM",
];

/// The symbols that supplies may have.
#[derive(Clone, Debug, Default)]
pub(super) struct Supplies(Vec<Arc<SymbolDef>>);

impl Supplies {
    /// Those of the request first, and then those that the sheet has already.
    pub fn of(request: &[Arc<SymbolDef>], sheet: &Sheet) -> Self {
        let usable = |def: &&Arc<SymbolDef>| {
            let mut pins = def.units.iter().flat_map(|u| &u.pins);
            let names = pins.next().is_some_and(|pin| pin.kind == PinKind::PowerIn) && pins.next().is_none();
            def.power && !def.local && names && def.written.is_some()
        };
        Self(
            request
                .iter()
                .chain(sheet.library.iter())
                .filter(usable)
                .cloned()
                .collect(),
        )
    }

    fn named(&self, name: &str) -> Option<&Arc<SymbolDef>> {
        self.0.iter().find(|def| short(&def.id) == name)
    }

    /// What a net of this name is.
    pub fn kind(&self, name: &str) -> NetKind {
        if is_ground(name) {
            return NetKind::Ground;
        }
        let upper = name.to_uppercase();
        let is_signal = upper
            .split(['_', '-', '.', ' '])
            .any(|word| SIGNALS.contains(&word.trim_end_matches(|c: char| c.is_ascii_digit())));
        let begins = upper.starts_with(['+', '-', 'V']) || upper.starts_with(|c: char| c.is_ascii_digit());
        // Nobody calls a signal +VSD_IO, though it says no voltage.
        let is_marked = upper
            .strip_prefix('+')
            .is_some_and(|rest| rest.starts_with(char::is_alphabetic));
        let is_usual = is_marked
            || SUPPLIES.iter().any(|usual| {
                let rest = upper.strip_prefix(usual);
                rest.is_some_and(|rest| rest.len() <= 1 || rest.starts_with(['_', '.']))
            });
        if self.named(name).is_some() || !is_signal && (is_usual || begins && volts(name).is_some()) {
            NetKind::Supply
        } else {
            NetKind::Signal
        }
    }

    /// The symbol for a supply or ground, its own or one that looks alike. Without any it is a label for all sheets.
    pub fn flag(&self, name: &str, kind: NetKind) -> Flag {
        let alike = || {
            let of_kind = |def: &&Arc<SymbolDef>| (kind == NetKind::Ground) == is_ground(short(&def.id));
            self.0.iter().find(of_kind)
        };
        match self.named(name).or_else(alike) {
            Some(def) => Flag::Supply(def.clone()),
            None => Flag::Label(LabelKind::Global(PortShape::Passive)),
        }
    }
}

fn short(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplies_are_known_by_their_names() {
        let supplies = Supplies::default();
        for name in [
            "+3V3", "VCC", "VDDA", "VBUS", "3V3", "+BATT", "-12V", "VDD_IO", "5V", "+VSD_IO",
        ] {
            assert_eq!(supplies.kind(name), NetKind::Supply, "{name}");
        }
        for name in [
            "SDA",
            "VBAT_SENSE",
            "3V3_EN",
            "5V_SW",
            "3V3_MODE1",
            "VOUT",
            "LEVEL1",
            "VREF",
            "IN+",
            "+5V_EN",
            "+VSD_SENSE",
        ] {
            assert_eq!(supplies.kind(name), NetKind::Signal, "{name}");
        }
        assert_eq!(supplies.kind("GNDA"), NetKind::Ground);
    }
}
