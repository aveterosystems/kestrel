//! What a part and its footprint are called in plain words, for people who do not read library names.

/// What a part is by the letters it is numbered with, where they can only mean one thing.
///
/// The letters are the class letters of IEEE 315-1975, clause 22, and what KiCad's own libraries number parts with.
const BY_LETTERS: &[(&str, &str)] = &[
    ("R", "Resistor"),
    ("RN", "Resistor network"),
    ("TH", "Thermistor"),
    ("C", "Capacitor"),
    ("L", "Inductor"),
    ("FB", "Ferrite bead"),
    ("D", "Diode"),
    ("LED", "LED"),
    ("Q", "Transistor"),
    ("Y", "Crystal"),
    ("X", "Crystal"),
    ("J", "Connector"),
    ("P", "Connector"),
    ("CN", "Connector"),
    ("SW", "Switch"),
    ("K", "Relay"),
    ("F", "Fuse"),
    ("BT", "Battery"),
    ("JP", "Jumper"),
    ("TP", "Test point"),
    ("H", "Mounting hole"),
    ("MH", "Mounting hole"),
];

/// What a part is by how the name of its library begins. The first that fits counts.
const BY_LIBRARY: &[(&str, &str)] = &[
    ("Amplifier", "Amplifier"),
    ("Transistor", "Transistor"),
    ("Transformer", "Transformer"),
    ("RF_Amplifier", "Amplifier"),
    ("Comparator", "Comparator"),
    ("Regulator", "Regulator"),
    ("Power_Management", "Power management"),
    ("Battery_Management", "Battery management"),
    ("Logic_LevelTranslator", "Level translator"),
    ("Driver_Motor", "Motor driver"),
    ("Reference_Voltage", "Voltage reference"),
    ("MCU", "Microcontroller"),
    ("CPU", "Processor"),
    ("FPGA", "FPGA"),
    ("CPLD", "CPLD"),
    ("Memory", "Memory"),
    ("Sensor", "Sensor"),
    ("Oscillator", "Oscillator"),
    ("Timer", "Timer"),
    ("Isolator", "Isolator"),
    ("Analog_ADC", "ADC"),
    ("Analog_DAC", "DAC"),
    ("Relay", "Relay"),
    ("Display", "Display"),
];

/// What a chip is by the words in the description of its symbol. The first that is found counts, so what a chip does
/// goes before what it also has.
const BY_DESCRIPTION: &[(&str, &str)] = &[
    ("level translator", "Level translator"),
    ("level shifter", "Level translator"),
    ("pmic", "Power management"),
    ("battery charger", "Battery charger"),
    ("microcontroller", "Microcontroller"),
    ("flash memory", "Memory"),
    ("eeprom", "Memory"),
    ("sdram", "Memory"),
    ("usb hub", "USB hub"),
    ("usb 2.0 hub", "USB hub"),
    ("step down", "Regulator"),
    ("step up", "Regulator"),
    ("buck converter", "Regulator"),
    ("boost converter", "Regulator"),
    ("voltage regulator", "Regulator"),
    ("linear regulator", "Regulator"),
    ("low dropout", "Regulator"),
    (" ldo", "Regulator"),
    ("operational amplifier", "Amplifier"),
    ("opamp", "Amplifier"),
    ("comparator", "Comparator"),
    ("optocoupler", "Optocoupler"),
    ("transceiver", "Transceiver"),
    ("temperature sensor", "Sensor"),
    ("transformer", "Transformer"),
    ("mosfet", "Transistor"),
    ("transistor", "Transistor"),
    ("esd protection", "ESD protection"),
];

/// What a part is, such as `Resistor`, from its symbol's library and name, its reference, and the description of its
/// symbol. `None` when they do not say.
pub fn what_it_is(symbol: &str, reference: &str, description: &str) -> Option<&'static str> {
    let (library, name) = symbol.split_once(':').unwrap_or(("", symbol));
    if library == "LED" || library == "Device" && name.starts_with("LED") {
        return Some(if name.contains("RGB") { "RGB LED" } else { "LED" });
    }
    if name.starts_with("SolderJumper") {
        return Some("Solder jumper");
    }
    let by_library = BY_LIBRARY.iter().find(|(start, _)| library.starts_with(start));
    let letters = reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    let by_letters = || BY_LETTERS.iter().find(|(known, _)| *known == letters);
    // Makers write `Level-Translator` and `ESD-Protection` as often as without the hyphen.
    let by_description = || {
        let description = format!(" {}", description.to_lowercase().replace('-', " "));
        BY_DESCRIPTION.iter().find(|(words, _)| description.contains(words))
    };
    let found = by_library.or_else(by_letters).or_else(by_description);
    found.map(|(_, what)| *what)
}

/// Words in the names of footprints that say nothing to a reader, or that others say already.
const LEFT_OUT: [&str; 8] = [
    "1EP",
    "ThermalVias",
    "Vertical",
    "Horizontal",
    "ClockwisePinNumbering",
    "LayoutBorder3x4y",
    "TopMnt",
    "",
];

/// What stands in front of a package, which the part says itself.
const LETTERS: [&str; 9] = ["R", "C", "CP", "L", "D", "FB", "LED", "Fuse", "Crystal"];

/// Words that KiCad's libraries write as one.
const JOINED: [(&str, &str); 8] = [
    ("PinHeader", "Pin header"),
    ("PinSocket", "Pin socket"),
    ("MountingHole", "Mounting hole"),
    ("TestPoint", "Test point"),
    ("TerminalBlock", "Terminal block"),
    ("SolderJumper", "Solder jumper"),
    ("HandSolder", "hand solder"),
    ("HandSoldering", "hand solder"),
];

/// The package of a footprint in plain words, and the measure that tells it from others of its kind: how far apart its
/// pins are, or else its rows, or else how wide it is. The library may be in front of the name, or not.
pub fn package(footprint: &str) -> (String, Option<String>) {
    let name = footprint.split_once(':').map_or(footprint, |(_, name)| name);
    let words: Vec<&str> = name.split('_').collect();
    let is_left_out = |word: &&str| {
        let is_metric = word.strip_suffix("Metric").is_some_and(is_number);
        LEFT_OUT.contains(word) || is_metric || word.starts_with("DIN0") || is_length(word)
    };
    let mut said: Vec<&str> = words.iter().copied().filter(|word| !is_left_out(word)).collect();
    if said.len() > 1 && LETTERS.contains(&said[0]) {
        said.remove(0);
    }
    let whole = |word: &str| {
        JOINED
            .iter()
            .find(|(joined, _)| *joined == word)
            .map(|(_, plain)| *plain)
    };
    let said: Vec<_> = said.into_iter().map(|word| whole(word).unwrap_or(word)).collect();
    let said = said.join(" ").replace("-1EP", "");
    let of = |letters: &str| {
        let mut found = words.iter().filter_map(|word| measure(word));
        found.find(|(of, _)| *of == letters).map(|(_, long)| length(long))
    };
    let telling = of("P").or_else(|| of("W")).or_else(|| of("D"));
    if said.is_empty() {
        return (name.to_owned(), None);
    }
    (said, telling)
}

/// Whether a word ends in how long something is, such as `L6.3mm` or `EdgePinOffset7.70mm`.
fn is_length(word: &str) -> bool {
    word.strip_suffix("mm")
        .is_some_and(|start| start.ends_with(|c: char| c.is_ascii_digit()))
}

/// What a word such as `P1.27mm` measures, and how much: `P` and `1.27`.
fn measure(word: &str) -> Option<(&str, &str)> {
    let word = word.strip_suffix("mm")?;
    let (letters, number) = word.split_at(word.find(|c: char| c.is_ascii_digit())?);
    let is_measure = letters.len() < 4 && letters.bytes().all(|c| c.is_ascii_alphabetic()) && is_number(number);
    is_measure.then_some((letters, number))
}

/// One number, or several with an `x` between them.
fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'x'))
}

fn length(number: &str) -> String {
    let short = match number.contains('.') {
        true => number.trim_end_matches('0').trim_end_matches('.'),
        false => number,
    };
    format!("{short} mm")
}

#[cfg(test)]
mod tests {
    use super::{package, what_it_is};

    #[test]
    fn parts_are_called_what_they_are() {
        for (symbol, reference, what) in [
            ("Device:R", "R12", Some("Resistor")),
            ("Device:LED_Small", "D3", Some("LED")),
            ("Diode:1N4148", "D4", Some("Diode")),
            ("Regulator_Linear:LM7805_TO220", "U1", Some("Regulator")),
            ("MCU_ST_STM32F4:STM32F405RGTx", "U2", Some("Microcontroller")),
            ("My parts:Thing", "U3", None),
            // European schematics number transistors with a T.
            ("Transistors:FDV301N", "T37", Some("Transistor")),
            ("My parts:Thing", "T1", None),
            // It may be a varistor or a potentiometer.
            ("Device:R_Potentiometer", "RV1", None),
            ("pic_programmer:R", "R?", Some("Resistor")),
            ("", "", None),
        ] {
            assert_eq!(what_it_is(symbol, reference, ""), what, "{symbol} {reference}");
        }
        // The symbols of a Feather board, some from libraries of its own.
        for (symbol, reference, about, what) in [
            (
                "nordic-lib-kicad-npm:nPM1300-QEXX",
                "U2",
                "PMIC, LED Driver, Battery Charger, QFN-32",
                Some("Power management"),
            ),
            (
                "Power_Protection:TPD3E001DRLR",
                "U3",
                "TPD3E001 Low-Capacitance 3-Channel ESD-Protection for High-Speed Data Interfaces",
                Some("ESD protection"),
            ),
            (
                "Mine:TXB0106RGY",
                "U6",
                "6-Bit Bidirectional Voltage-Level Translator, Auto Direction Sensing and ±15-kV ESD Protection",
                Some("Level translator"),
            ),
            (
                "Device:LED_ARGB",
                "D3",
                "RGB LED, anode/red/green/blue",
                Some("RGB LED"),
            ),
            (
                "Jumper:SolderJumper_2_Bridged",
                "JP1",
                "Solder Jumper, 2-pole, closed/bridged",
                Some("Solder jumper"),
            ),
            // Only a chip needs its description.
            ("Mine:R", "R1", "Resistor for a comparator", Some("Resistor")),
        ] {
            assert_eq!(what_it_is(symbol, reference, about), what, "{symbol} {reference}");
        }
    }

    #[test]
    fn footprints_are_called_by_package_and_pitch() {
        for (id, name, long) in [
            ("Resistor_SMD:R_0603_1608Metric", "0603", ""),
            (
                "Resistor_SMD:R_0603_1608Metric_Pad0.98x0.95mm_HandSolder",
                "0603 hand solder",
                "",
            ),
            (
                "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
                "Axial",
                "10.16 mm",
            ),
            ("Capacitor_THT:CP_Radial_D5.0mm_P2.50mm", "Radial", "2.5 mm"),
            ("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", "SOIC-8", "1.27 mm"),
            (
                "Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm",
                "QFN-56",
                "0.4 mm",
            ),
            ("Package_DIP:DIP-28_W7.62mm", "DIP-28", "7.62 mm"),
            ("LED_THT:LED_D5.0mm", "LED", "5 mm"),
            (
                "Connector:PinHeader_1x04_P2.54mm_Vertical",
                "Pin header 1x04",
                "2.54 mm",
            ),
            ("Package_TO_SOT_SMD:SOT-23-5", "SOT-23-5", ""),
            ("Connector:USB_C_Receptacle", "USB C Receptacle", ""),
            (
                "Connector_Dsub:DSUB-9_Socket_Horizontal_P2.77x2.84mm_EdgePinOffset7.70mm_Housed",
                "DSUB-9 Socket Housed",
                "2.77x2.84 mm",
            ),
            ("P10mm", "P10mm", ""),
            ("", "", ""),
        ] {
            let long = (!long.is_empty()).then(|| long.to_owned());
            assert_eq!(package(id), (name.to_owned(), long), "{id}");
        }
    }
}
