//! Which names are worth making room for on a wire that already joins all of its net. The others get what is left:
//! `quiet_names`.
//!
//! The rule is our own, and follows what designers do in KiCad's demo projects. Of the nets that one wire joins there,
//! 72 % have a label if a connector is on them, 36 % if one IC and small parts are, and 22 % if there are only small
//! parts. Of the labels beside one IC, nearly half say what the pin says already.

use ecad_nets::volts;

use super::{Circuit, Piece};

/// A part with more pins than this has names on them that tell something.
const SMALL: usize = 3;
/// So many names that differ in their numbers alone are a bus.
const BUS: usize = 3;

/// Whether the name of a net tells more than what is drawn: that it leaves the board or runs between two ICs, its
/// voltage, or its place in a bus. A voltage that a pin on the net says already tells nothing.
pub(super) fn tells(circuit: &Circuit, net: usize) -> bool {
    let name = &*circuit.nets[net].name;
    if is_in_bus(circuit, name) {
        return true;
    }
    let is_on = |piece: &&Piece| piece.pins.iter().any(|pin| pin.net == Some(net));
    let (signs, pieces): (Vec<&Piece>, Vec<&Piece>) =
        circuit.pieces.iter().filter(is_on).partition(|piece| piece.is_sign());
    // The name only says which net on the sheet a flag is for.
    if !signs.is_empty() && pieces.is_empty() {
        return false;
    }
    // A name for a net that is there already moves nothing.
    if pieces.is_empty() && circuit.nets[net].islands.len() == 1 {
        return false;
    }
    // It's there for something still to come.
    if pieces.len() < 2 {
        return true;
    }
    let is_said = pieces.iter().any(|piece| {
        let mut pins = std::iter::zip(&piece.pins, piece.pin_defs());
        pins.any(|(pin, def)| pin.net == Some(net) && says(&def.name, name))
    });
    let leaves = pieces.iter().any(|piece| piece.is_connector());
    let ics = pieces.iter().filter(|piece| piece.pins.len() > SMALL).count();
    let is_voltage = name.starts_with(['V', 'v', '+', '-']) || volts(name).is_some();
    leaves || ics > 1 || is_voltage && !is_said
}

fn is_in_bus(circuit: &Circuit, name: &str) -> bool {
    let stem = |name: &str| name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let is_alike = |other: &str| stem(other) < other.len() && other[..stem(other)] == name[..stem(name)];
    is_alike(name) && circuit.nets.iter().filter(|net| is_alike(&net.name)).count() >= BUS
}

/// What the pins of a transistor or diode are called by their first letters.
const TERMINALS: [&str; 8] = [
    "GATE",
    "DRAIN",
    "SOURCE",
    "BASE",
    "COLLECTOR",
    "EMITTER",
    "ANODE",
    "CATHODE",
];

/// Whether one of the names of a pin is the name of the net, or the last word of it: SW says BUCK_SW.
fn says(pin: &str, name: &str) -> bool {
    let plain = |text: &str| -> String {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_uppercase).collect()
    };
    let (whole, last) = (plain(name), plain(name.rsplit('_').next().unwrap_or(name)));
    let mut names = pin.split('/').map(plain).filter(|pin| !pin.is_empty());
    names.any(|pin| pin == whole || pin == last || TERMINALS.contains(&&*last) && last.starts_with(&pin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_says_the_last_word_of_a_name() {
        assert!(says("SW", "BUCK_SW") && says("~{RESET}/PA0", "RESET") && says("CC1", "CC1") && says("G", "VM_GATE"));
        assert!(!says("1", "UPDI") && !says("", "LED_A") && !says("PA1", "SDA"));
    }
}
