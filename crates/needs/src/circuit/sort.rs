//! What sort of part something is. Its reference says it best, then the names of its symbol and footprint.

use super::Pin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sort {
    Resistor,
    Capacitor,
    /// An inductor.
    Coil,
    /// A ferrite bead.
    Bead,
    Fuse,
    Diode,
    Led,
    /// What takes up electrostatic discharge: one diode or an array of them.
    Protector,
    Transistor,
    Crystal,
    Connector,
    Button,
    Jumper,
    Antenna,
    /// Everything with three pins or more that is none of these.
    Chip,
    /// Holes, test points, logos.
    Other,
}

const BY_LETTERS: &[(&str, Sort)] = &[
    ("R", Sort::Resistor),
    ("RN", Sort::Resistor),
    ("RV", Sort::Resistor),
    ("NTC", Sort::Resistor),
    ("C", Sort::Capacitor),
    ("L", Sort::Coil),
    ("FB", Sort::Bead),
    ("F", Sort::Fuse),
    ("D", Sort::Diode),
    ("LED", Sort::Led),
    ("Q", Sort::Transistor),
    ("Y", Sort::Crystal),
    ("J", Sort::Connector),
    ("P", Sort::Connector),
    ("CN", Sort::Connector),
    ("CON", Sort::Connector),
    ("USB", Sort::Connector),
    ("BT", Sort::Connector),
    ("BAT", Sort::Connector),
    ("SW", Sort::Button),
    ("JP", Sort::Jumper),
    ("SJ", Sort::Jumper),
    ("NT", Sort::Jumper),
    ("U", Sort::Chip),
    ("IC", Sort::Chip),
    ("VR", Sort::Chip),
    ("ANT", Sort::Antenna),
    ("AE", Sort::Antenna),
    ("TP", Sort::Other),
    ("H", Sort::Other),
    ("MH", Sort::Other),
    ("FID", Sort::Other),
];

/// Parts of the names of symbols and footprints. The first that is there counts.
const BY_NAME: &[(&str, Sort)] = &[
    (":mountinghole", Sort::Other),
    (":testpoint", Sort::Other),
    ("jumper", Sort::Jumper),
    ("nettie", Sort::Jumper),
    ("device:antenna", Sort::Antenna),
    ("rf_antenna", Sort::Antenna),
    ("switch:", Sort::Button),
    ("button", Sort::Button),
    ("sw_push", Sort::Button),
    ("sw_sp", Sort::Button),
    ("connector", Sort::Connector),
    ("conn_", Sort::Connector),
    ("conn-", Sort::Connector),
    ("pinheader", Sort::Connector),
    ("pinsocket", Sort::Connector),
    ("hdr-", Sort::Connector),
    ("usb-c", Sort::Connector),
    ("dc-in", Sort::Connector),
    ("dsub", Sort::Connector),
    ("jst_", Sort::Connector),
    ("terminalblock", Sort::Connector),
    ("battery", Sort::Connector),
    ("crystal:", Sort::Crystal),
    ("device:crystal", Sort::Crystal),
    ("device:resonator", Sort::Crystal),
    ("device:ferrite", Sort::Bead),
    ("led_", Sort::Led),
    ("resistor", Sort::Resistor),
    ("capacitor", Sort::Capacitor),
];

/// Makers' names for protectors, as their type numbers begin.
const PROTECTORS: &[&str] = &[
    "tvs", "esd", "tpd", "usblc", "prtr", "rclamp", "pusb", "ip42", "sp05", "srv05", "nup", "smaj", "smbj", "smcj",
    "cdsot", "pesd", "d1213", "cm1213", "sm712", "sm6t", "sm15t", "p4ke", "p6ke", "p4sma", "p6smb", "gsot", "uclamp",
];

impl Sort {
    pub fn of(reference: &str, about: &str, pins: &[Pin]) -> Self {
        let letters = reference
            .trim_end_matches(|c: char| !c.is_ascii_alphabetic())
            .to_uppercase();
        let by_letters = BY_LETTERS.iter().find(|(l, _)| *l == letters).map(|(_, sort)| *sort);
        let by_name = || {
            BY_NAME
                .iter()
                .find(|(name, _)| about.contains(name))
                .map(|(_, sort)| *sort)
        };
        let loose = || match &*letters {
            l if l.starts_with("LED") => Some(Self::Led),
            l if l.ends_with("SW") => Some(Self::Button),
            _ => None,
        };
        let plain = || {
            about
                .split(' ')
                .next()
                .is_some_and(|symbol| symbol.ends_with(":r"))
                .then_some(Self::Resistor)
        };
        let has_supply = || pins.iter().any(|p| p.is_supply_name() || p.says(&["OE", "EN"]));
        let sort = by_letters.or_else(loose).or_else(by_name).or_else(plain);
        match sort {
            _ if pins.is_empty() => Self::Other,
            Some(Self::Antenna) => Self::Antenna,
            _ if distinct(pins) < 2 => Self::Other,
            Some(Self::Diode | Self::Chip) | None if is_protector(about) => Self::Protector,
            Some(Self::Diode) if is_led(about) => Self::Led,
            // Crystals and oscillators share footprints and letters, but only one of them takes a supply.
            Some(Self::Crystal) if has_supply() => Self::Chip,
            None if letters == "X" && !has_supply() => Self::Crystal,
            Some(Self::Chip) | None if is_display(pins) => Self::Led,
            None if pins.len() > 2 => Self::Chip,
            None => Self::Other,
            Some(sort) => sort,
        }
    }
}

fn distinct(pins: &[Pin]) -> usize {
    let mut numbers: Vec<&str> = pins.iter().map(|p| &*p.number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers.len()
}

/// Seven segments and no supply: a decoder has the same names, but takes one.
fn is_display(pins: &[Pin]) -> bool {
    let has = |name: &str| pins.iter().any(|p| p.name == name);
    ["A", "B", "C", "D", "E", "F", "G"].into_iter().all(has) && !pins.iter().any(Pin::is_supply_name)
}

/// By the beginning of any word, so that a chip that only mentions its protection is not one.
fn is_protector(about: &str) -> bool {
    let words = || {
        about
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
    };
    let is_type = |word: &str| PROTECTORS.iter().any(|p| word.starts_with(p));
    // SMF alone is a package, which other diodes come in as well.
    let is_smf = |word: &str| {
        word.strip_prefix("smf")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    about.contains("power_protection:") || words().any(|word| is_type(word) || is_smf(word))
}

fn is_led(about: &str) -> bool {
    about.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == "led")
}

#[cfg(test)]
mod tests {
    use super::super::sketch::pins;
    use super::*;

    #[test]
    fn parts_are_known_by_their_letters_and_then_by_their_names() {
        let two = pins(&["A", "B"]);
        let four = pins(&["EN", "GND", "OUT", "VDD"]);
        let crystal = pins(&["1", "GND", "3", "GND"]);
        for (reference, about, pins, wanted) in [
            ("R5", "device:r resistor_smd:r_0402 10k", &two, Sort::Resistor),
            // An inductor on the footprint of a resistor is one still.
            ("L101", "device:l resistor_smd:r_1206 10uh", &two, Sort::Coil),
            ("RCAN1", "device:r r_0805 120", &two, Sort::Resistor),
            ("CO2", "lib:conn_8 conn-smd_8p", &two, Sort::Connector),
            ("D3", "device:led led_smd:led_0603 red", &two, Sort::Led),
            ("D4", "diode:smbj24a smb smbj24a", &two, Sort::Protector),
            ("D5", "device:d d_sma 1n4004", &two, Sort::Diode),
            ("D6", "device:d_tvs_dual sot-23 sm712", &two, Sort::Protector),
            ("D7", "device:d_zener d_smf smf5v0a", &two, Sort::Protector),
            // The same package holds other diodes.
            ("D8", "device:d_schottky d_smf ss14", &two, Sort::Diode),
            (
                "U3",
                "power_protection:tpd3e001 sot-553 tpd3e001",
                &four,
                Sort::Protector,
            ),
            // The library of analogue switches is not one of buttons.
            ("U7", "analog_switch:dg411 soic-16 dg411", &four, Sort::Chip),
            ("U4", "interface:max202 soic-16 max202", &four, Sort::Chip),
            ("Y1", "device:crystal_gnd24 crystal_3225 12mhz", &crystal, Sort::Crystal),
            ("X1", "oscillator:asv crystal_3225 20mhz", &four, Sort::Chip),
            ("X2", "lib:smd-5032 osc-smd 8mhz", &two, Sort::Crystal),
            ("H1", "mechanical:mountinghole_pad m3", &two, Sort::Other),
        ] {
            assert_eq!(Sort::of(reference, about, pins), wanted, "{reference}");
        }
    }
}
