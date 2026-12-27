//! What the name of a pin says. Data sheets agree on few names, so each finder asks for all it knows.

use super::Pin;

const SUPPLIES: &[&str] = &[
    "V", "VCC", "VDD", "VDDA", "VDDIO", "VDDQ", "VDDD", "VDDH", "VCCA", "VCCB", "VCCD", "VCCIO", "VCCINT", "VCCO",
    "VCCAUX", "VIN", "PVIN", "AVIN", "SVIN", "VI", "AVDD", "DVDD", "IOVDD", "PVDD", "OVDD", "AVCC", "DVCC", "PVCC",
    "VBAT", "VBUS", "VREF", "VREFP", "VS", "VSUP", "VSUPPLY", "VM", "VMOT", "VP", "VCAP", "VDDCORE", "VDDPLL", "VPLL",
    "DEC", "DECD", "DECN", "DECUSB", "VREG", "REGN", "INTVCC", "VLDO", "LDO", "VSYS", "SYS", "VOUT", "VO", "BAT",
    "PMID", "VAC", "VPP", "VBACKUP", "VLOGIC", "VSTBY", "VH", "VL", "VDDRF", "VDDUSB", "VUSB", "VBUSOUT", "VCCPLL",
];

/// Pins that look at a line, or tell of it.
const LOOKING: &[&str] = &["SENSE", "SNS", "DET", "MON", "PG", "PGOOD", "EN"];

impl Pin {
    /// Whether one of the words of its name is any of these. `VOUT2` and `VOUT` are the same here, and so are
    /// `VDD_IO` and `VDD`.
    pub fn says(&self, words: &[&str]) -> bool {
        is_called(&self.name, words)
    }

    /// Whether its name is that of a supply input or of an internal supply.
    pub fn is_supply_name(&self) -> bool {
        is_supply_name(&self.name)
    }

    /// Whether it only looks at a line. It may be named after a supply nevertheless: `VBUS_SENSE`.
    pub fn is_sense(&self) -> bool {
        is_called(&self.name, LOOKING)
    }

    /// Whether it is the metal around a connector.
    pub fn is_shield(&self) -> bool {
        self.says(&["SHIELD", "SHELL", "SH", "MP"])
    }

    /// Its name without the sign at its end, and that sign, as in `CS+` or `SRN`.
    pub fn signed(&self) -> Option<(&str, bool)> {
        let name = self.name.as_str();
        let (at, sign) = name.char_indices().next_back()?;
        match sign {
            '+' | 'P' | 'H' => Some((&name[..at], true)),
            '-' | 'N' | 'M' | 'L' => Some((&name[..at], false)),
            _ => None,
        }
    }
}

/// Whether one of the words of a name in capital letters is any of these.
pub(crate) fn is_called(name: &str, wanted: &[&str]) -> bool {
    let mut words = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty());
    words.any(|word| {
        let bare = word.trim_end_matches(|c: char| c.is_ascii_digit());
        wanted.contains(&word) || !bare.is_empty() && wanted.contains(&bare)
    })
}

/// Whether a name in capital letters is one that supplies have, of a pin or of a net.
pub(crate) fn is_supply_name(name: &str) -> bool {
    !is_called(name, LOOKING) && (is_called(name, SUPPLIES) || matches!(name, "V+" | "V-") || starts_with_volts(name))
}

/// `3V3`, `1.8V` and `+5V` name a supply.
fn starts_with_volts(name: &str) -> bool {
    let name = name.trim_start_matches('+');
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    rest.len() < name.len() && rest.starts_with('V')
}

#[cfg(test)]
mod tests {
    use super::super::sketch::pin;

    #[test]
    fn names_are_read_by_their_words() {
        for (name, words, wanted) in [
            ("VOUT2", &["VOUT"][..], true),
            ("P0.18/~RESET", &["RESET"], true),
            ("SW", &["SW"], true),
            // Part of a word is not the word.
            ("SWDIO", &["SW"], false),
            ("INT", &["IN"], false),
        ] {
            assert_eq!(pin(name).says(words), wanted, "{name}");
        }
        for (name, wanted) in [
            ("VDD_IO", true),
            ("3V3", true),
            ("V+", true),
            ("DEC4", true),
            ("D3", false),
            // An input of an amplifier.
            ("+", false),
            ("VSW", false),
            ("VBUS_SENSE", false),
        ] {
            assert_eq!(pin(name).is_supply_name(), wanted, "{name}");
        }
        assert_eq!(pin("CS+").signed(), Some(("CS", true)));
        assert_eq!(pin("SRN").signed(), Some(("SR", false)));
    }
}
