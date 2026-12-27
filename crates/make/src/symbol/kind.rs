//! What a pin does, in the words of datasheets and by its name.

use ecad_model::PinKind;

/// The words that stand for a kind, the usual one first. Letters are small, and what isn't a letter or a digit is a
/// space.
const WORDS: [(PinKind, &[&str]); 12] = [
    (
        PinKind::Input,
        &[
            "input",
            "i",
            "in",
            "di",
            "ai",
            "digital input",
            "analog input",
            "analogue input",
            "logic input",
        ],
    ),
    (
        PinKind::Output,
        &[
            "output",
            "o",
            "out",
            "do",
            "ao",
            "digital output",
            "analog output",
            "analogue output",
        ],
    ),
    (
        PinKind::Bidirectional,
        &[
            "bidirectional",
            "i o",
            "io",
            "b",
            "in out",
            "input output",
            "dio",
            "digital i o",
        ],
    ),
    (
        PinKind::TriState,
        &["tri state", "tristate", "3 state", "three state", "z"],
    ),
    (PinKind::Passive, &["passive", "pas"]),
    (PinKind::Free, &["free"]),
    (PinKind::Unspecified, &["unspecified"]),
    (
        PinKind::PowerIn,
        &[
            "power in",
            "power",
            "p",
            "pwr",
            "s",
            "ps",
            "supply",
            "power supply",
            "power input",
            "ground",
            "gnd",
            "g",
        ],
    ),
    (PinKind::PowerOut, &["power out", "power output", "po", "supply output"]),
    (
        PinKind::OpenCollector,
        &["open collector", "oc", "open drain", "od", "open drain output"],
    ),
    (PinKind::OpenEmitter, &["open emitter", "oe", "open source"]),
    (
        PinKind::NoConnect,
        &[
            "no connect",
            "nc",
            "n c",
            "dnc",
            "not connected",
            "no connection",
            "do not connect",
        ],
    ),
];

/// What a kind is called in the interface.
pub fn kind_name(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Input => "Input",
        PinKind::Output => "Output",
        PinKind::Bidirectional => "Bidirectional",
        PinKind::TriState => "Tri-state",
        PinKind::Passive => "Passive",
        PinKind::Free => "Free",
        PinKind::Unspecified => "Unspecified",
        PinKind::PowerIn => "Power input",
        PinKind::PowerOut => "Power output",
        PinKind::OpenCollector => "Open collector",
        PinKind::OpenEmitter => "Open emitter",
        PinKind::NoConnect => "No connect",
    }
}

/// The kind that words of a datasheet stand for.
pub(super) fn by_words(text: &str) -> Option<PinKind> {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let found = WORDS.iter().find(|(_, words)| words.contains(&&*plain));
    found.map(|(kind, _)| *kind)
}

/// The kind that a name gives away, by the names in KLC S4.4 and those that are as common.
pub(super) fn by_name(name: &str) -> Option<PinKind> {
    let plain = plain(name);
    if is_ground(name) || is_supply(name) {
        return Some(PinKind::PowerIn);
    }
    let starts = |words: &[&str]| {
        words
            .iter()
            .any(|word| plain.trim_end_matches(|c: char| c.is_ascii_digit()) == *word)
    };
    Some(match () {
        () if starts(&["NC", "DNC", "N.C."]) => PinKind::NoConnect,
        () if starts(&["VOUT", "VREGOUT"]) => PinKind::PowerOut,
        () if starts(&["EP", "PAD", "EPAD", "EXP"]) => PinKind::Passive,
        () if starts(&["SDA", "SDIO", "DIO", "IO", "GPIO"]) => PinKind::Bidirectional,
        () if starts(&[
            "SDI", "MOSI", "SCK", "SCL", "SCLK", "CLK", "CLKIN", "CS", "CSB", "NCS", "EN", "RST", "NRST", "RESET",
            "RX", "RXD",
        ]) =>
        {
            PinKind::Input
        }
        () if starts(&["SDO", "MISO", "TX", "TXD", "CLKOUT", "INT", "IRQ"]) => PinKind::Output,
        () => return None,
    })
}

/// Whether a name is that of the lower supply, or of the pad under the body, which nearly always joins it.
pub(super) fn is_ground(name: &str) -> bool {
    let plain = plain(name);
    plain.contains("GND")
        || plain.starts_with("VSS")
        || plain.starts_with("VEE")
        || matches!(&*plain, "AVSS" | "DVSS" | "V-" | "GROUND")
}

/// Whether a name is that of a supply.
pub(super) fn is_supply(name: &str) -> bool {
    const SUPPLIES: [&str; 7] = ["VDD", "VCC", "VBAT", "VIN", "VAA", "VBUS", "V+"];
    let plain = plain(name);
    let own = plain.trim_start_matches(['A', 'D', 'P']);
    SUPPLIES.iter().any(|supply| own.starts_with(supply))
}

/// In capitals and without a bar or what sets an index lower.
fn plain(name: &str) -> String {
    name.to_uppercase().replace(['~', '{', '}', '_', ' '], "")
}

/// A kind in a file or in the words of the assistant.
pub(super) mod written {
    use super::*;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(kind: &Option<PinKind>, to: S) -> Result<S::Ok, S::Error> {
        let word = kind.and_then(|kind| WORDS.iter().find(|(other, _)| *other == kind));
        to.serialize_str(word.map_or("", |(_, words)| words[0]))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<PinKind>, D::Error> {
        let text = String::deserialize(from)?;
        match text.trim() {
            "" => Ok(None),
            text => by_words(text).map(Some).ok_or_else(|| {
                let words: Vec<&str> = WORDS.iter().map(|(_, words)| words[0]).collect();
                D::Error::custom(format!(
                    "“{text}” isn't a kind of pin. Use one of: {}",
                    words.join(", ")
                ))
            }),
        }
    }
}
