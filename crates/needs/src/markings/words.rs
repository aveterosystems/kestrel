//! What of a value says the purpose of a part: "3V3 out" does, and "USB4105-GF-A" doesn't.

/// Beginnings of what KiCad's symbols have for a value until somebody changes it.
const GENERIC: &[&str] = &[
    "conn_",
    "screw_terminal",
    "sw_",
    "usb_",
    "led",
    "jumper",
    "solderjumper",
    "testpoint",
    "battery",
    "barrel_jack",
    "audiojack",
    "potentiometer",
    "r_",
    "~",
];

/// Words about the body of a part, which can be seen.
const ABOUT_THE_BODY: &[&str] = &[
    "JST",
    "PH",
    "XH",
    "GH",
    "SH",
    "ZH",
    "EH",
    "MOLEX",
    "PHOENIX",
    "HEADER",
    "CONN",
    "CONNECTOR",
    "TERMINAL",
    "BLOCK",
    "SOCKET",
    "PIN",
    "PINS",
    "SMD",
    "THT",
    "BUTTON",
    "SWITCH",
    "TACT",
];

const COLOURS: &[&str] = &[
    "RED", "GREEN", "BLUE", "YELLOW", "ORANGE", "AMBER", "WHITE", "LED", "RGB",
];

/// The words of a value that say what a part is for, as they are printed. `None` when none does.
pub(super) fn of_value(value: &str, footprint: &str) -> Option<String> {
    let lower = value.trim().to_lowercase();
    if GENERIC.iter().any(|generic| lower.starts_with(generic)) && !lower.contains(' ') {
        return None;
    }
    let words = value.split_whitespace();
    let kept: Vec<String> = words
        .filter(|word| says_purpose(word, footprint))
        .map(printed)
        .collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

fn says_purpose(word: &str, footprint: &str) -> bool {
    let upper = word.to_uppercase();
    let is_size = upper.ends_with("MM") && upper.starts_with(|c: char| c.is_ascii_digit());
    let is_dsub = |part: &str| {
        part.strip_prefix("DB")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let is_known = |part: &str| ABOUT_THE_BODY.contains(&part) || COLOURS.contains(&part) || is_dsub(part);
    // As in RED-LED and DB9-FEMALE.
    let is_known = is_known(&upper) || upper.split('-').any(is_dsub) || upper.split('-').all(is_known);
    !is_size && !is_known && !is_part_number(word, footprint)
}

/// Makers' numbers have many digits or many dashes, or are in the name of the footprint.
fn is_part_number(word: &str, footprint: &str) -> bool {
    let digits = word.chars().filter(char::is_ascii_digit).count();
    let letters = |text: &str| -> String {
        let all = text.chars().filter(char::is_ascii_alphanumeric);
        all.map(|c| c.to_ascii_lowercase()).collect()
    };
    let short = letters(word);
    let is_in_footprint = digits > 0 && short.len() > 5 && letters(footprint).contains(&short);
    digits > 3 || digits > 0 && word.matches('-').count() > 1 || is_in_footprint
}

/// Capitals, as silkscreen has them. What has a figure in it stays, as mA and MA differ.
fn printed(word: &str) -> String {
    match word.contains(|c: char| c.is_ascii_digit()) {
        true => word.to_owned(),
        false => word.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_says_a_purpose_or_nothing() {
        let usb = "Connector_USB:USB_C_Receptacle_GCT_USB4105-xx-A";
        for (value, footprint, wanted) in [
            ("7-12V IN", "", Some("7-12V IN")),
            ("3V3 out", "", Some("3V3 OUT")),
            ("RS-485", "", Some("RS-485")),
            ("USB-C power", usb, Some("USB-C POWER")),
            ("Cell JST PH", "JST_PH_S2B", Some("CELL")),
            ("SPI/INT 1.27mm", "", Some("SPI/INT")),
            ("Red CHG", "", Some("CHG")),
            ("green", "", None),
            ("YELLOW-LED", "", None),
            ("DB9-FEMALE", "", None),
            ("DB25FEMELLE", "", None),
            ("USB4105-GF-A", usb, None),
            ("TYPE-C-31-M-12", "USB_C_Receptacle_HRO_TYPE-C-31-M-12", None),
            ("S2B-PH-SM4-TB", "", None),
            ("Conn_01x04", "", None),
            ("SW_Push", "", None),
            ("", "", None),
        ] {
            assert_eq!(of_value(value, footprint).as_deref(), wanted, "{value}");
        }
    }
}
