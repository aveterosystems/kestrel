//! What a part that people plug into, press or look at is for: by its value, and else by what it is joined to.

use ecad_model::NetId;

use super::words::of_value;
use crate::circuit::{Circuit, Sort, is_supply_name};

/// Buses by the ends of the names of their nets. The first with all of them counts.
const BUSES: &[(&str, &[&str])] = &[
    ("SWD", &["SWDIO", "SWCLK"]),
    ("JTAG", &["TCK", "TMS"]),
    ("UPDI", &["UPDI"]),
    ("I2C", &["SDA", "SCL"]),
    ("SPI", &["MOSI", "MISO"]),
    ("CAN", &["CANH", "CANL"]),
    ("CAN", &["CAN_H", "CAN_L"]),
    ("UART", &["TX", "RX"]),
    ("UART", &["TXD", "RXD"]),
];

/// Plugs by what is in the names of their symbols and footprints.
const PLUGS: &[(&str, &str)] = &[
    ("usb_c", "USB-C"),
    ("usb-c", "USB-C"),
    ("usb", "USB"),
    ("hdmi", "HDMI"),
    ("rj45", "ETHERNET"),
    ("microsd", "MICROSD"),
];

/// Words in the names of nets that say no more than that there is a light or a button, and at what.
const EMPTY_WORDS: &[&str] = &["LED", "BTN", "BUTTON", "SW", "KEY", "MCU", "GPIO", "K", "A"];

/// More pins than these on a debugging port are one of the usual plugs, whose cable fits one way.
const FEW_PINS: usize = 6;

impl Circuit<'_> {
    /// Whether somebody who uses the board wants to know what this part is for.
    pub(super) fn wants_function(&self, part: usize) -> bool {
        matches!(
            self.sort(part),
            Sort::Connector | Sort::Button | Sort::Jumper | Sort::Led
        ) || self.is_trimmer(part)
            || self.is_test_point(part)
    }

    /// What it is for, in the words of the silkscreen.
    pub(super) fn function(&self, part: usize) -> Option<String> {
        if !self.wants_function(part) || self.part(part).pins.is_empty() {
            return None;
        }
        let footprint = &self.board.footprints[part];
        if self.is_test_point(part) {
            return self.net_word(self.part(part).pins[0].net);
        }
        let by_value = || of_value(footprint.value(), &footprint.library);
        match self.sort(part) {
            Sort::Connector => by_value().or_else(|| self.connector_function(part)),
            Sort::Button => by_value().or_else(|| self.signal_word(part)),
            Sort::Led => by_value().or_else(|| self.light_function(part)),
            Sort::Jumper => by_value(),
            // The value of a trimmer is its resistance.
            _ => None,
        }
    }

    fn is_trimmer(&self, part: usize) -> bool {
        let part = self.part(part);
        ["potentiometer", "trimmer"]
            .iter()
            .any(|word| part.about.contains(word))
    }

    /// Or a header with a single pin, which is for a probe or a wire.
    fn is_test_point(&self, part: usize) -> bool {
        let part = self.part(part);
        let letters = part.reference.trim_end_matches(|c: char| c.is_ascii_digit());
        letters == "TP" || part.about.contains(":testpoint") || part.about.contains("1x01") && part.pins.len() == 1
    }

    fn connector_function(&self, part: usize) -> Option<String> {
        let about = &self.part(part).about;
        if let Some((_, plug)) = PLUGS.iter().find(|(name, _)| about.contains(name)) {
            return Some((*plug).to_owned());
        }
        let pins = &self.part(part).pins;
        let nets: Vec<String> = pins.iter().map(|pin| self.net(pin.net).short.to_uppercase()).collect();
        let is_there = |end: &&str| {
            let is_it = |net: &String| net.strip_suffix(*end).is_some_and(|before| !ends_in_letter(before));
            nets.iter().any(is_it)
        };
        let bus = BUSES.iter().find(|(_, ends)| ends.iter().all(&is_there));
        bus.map(|(name, _)| (*name).to_owned())
            .or_else(|| self.supply_function(part))
    }

    /// Whether it is a plug for debugging with a standard of its own.
    pub(super) fn is_debug_header(&self, part: usize) -> bool {
        let is_debugging = |words: String| ["SWD", "JTAG"].contains(&&*words);
        self.part(part).pins.len() > FEW_PINS && self.connector_function(part).is_some_and(is_debugging)
    }

    /// A connector with nothing but one supply and its ground: which supply, and which way it goes.
    fn supply_function(&self, part: usize) -> Option<String> {
        let mut nets: Vec<NetId> = self.part(part).pins.iter().map(|pin| pin.net).collect();
        nets.retain(|net| !self.is_ground(*net) && !self.board.is_unconnected(*net));
        nets.dedup();
        let [net] = nets[..] else { return None };
        let rail = self.rails([net]).pop()?;
        let way = if rail.source == Some(part) { "IN" } else { "OUT" };
        let what = match self.net(net).volts {
            Some(_) => self.net_word(net)?.trim_start_matches('+').to_owned(),
            None => "POWER".to_owned(),
        };
        Some(format!("{what} {way}"))
    }

    /// The name of the one signal that a part is on.
    fn signal_word(&self, part: usize) -> Option<String> {
        let nets = self.part(part).pins.iter().map(|pin| pin.net);
        let mut words: Vec<String> = nets
            .filter(|net| !self.is_power(*net))
            .filter_map(|n| self.net_word(n))
            .collect();
        words.dedup();
        let [word] = &words[..] else { return None };
        telling(word)
    }

    /// A light shows the signal behind its resistor, the coil of a relay it is on, or that there is power.
    fn light_function(&self, part: usize) -> Option<String> {
        let ends = self.ends(part)?;
        let behind = |net: NetId| {
            // Everything is behind some resistor on a supply.
            let resistors = self
                .of_sort(net, Sort::Resistor)
                .filter(move |_| !self.is_power(net))
                .filter_map(move |at| self.across(at.0, net));
            std::iter::once(net).chain(resistors)
        };
        let all: Vec<NetId> = ends.into_iter().flat_map(behind).collect();
        let signal = || {
            all.iter()
                .filter(|net| !self.is_power(**net))
                .find_map(|net| telling(&self.net_word(*net)?))
        };
        let relay = || {
            let on = all
                .iter()
                .filter(|net| !self.is_power(**net))
                .flat_map(|net| self.on(*net));
            let relay = on.map(|at| self.name(at.0)).find(|name| name.starts_with('K'))?;
            Some(format!("{relay} ON"))
        };
        let is_power = || {
            let supplies = all
                .iter()
                .filter(|net| self.is_power(**net) && !self.is_ground(**net))
                .count();
            let grounds = all.iter().filter(|net| self.is_ground(**net)).count();
            supplies > 0 && grounds > 0
        };
        signal()
            .or_else(relay)
            .or_else(|| is_power().then(|| "POWER".to_owned()))
    }

    /// Whether a net is a ground or a supply.
    pub(super) fn is_power(&self, net: NetId) -> bool {
        let of = self.net(net);
        of.is_ground
            || of.volts.is_some() && !self.is_unnamed(net)
            || self.power_names.contains(&of.short)
            || is_supply_name(&of.short.to_uppercase())
    }
}

/// So that `MATRIX` doesn't end in `RX`.
fn ends_in_letter(text: &str) -> bool {
    text.ends_with(|c: char| c.is_ascii_alphabetic())
}

/// A name without the words that say nothing. `None` if nothing is left.
fn telling(word: &str) -> Option<String> {
    // `LEDGK` is one end of a green light.
    let is_end = |word: &str| word.strip_prefix("LED").is_some_and(|end| end.len() <= 2);
    let is_empty = |word: &&str| EMPTY_WORDS.contains(&&*word.to_uppercase()) || is_end(&word.to_uppercase());
    let words: Vec<&str> = word.split('_').filter(|word| !word.is_empty()).collect();
    let left: Vec<&str> = words.iter().copied().filter(|word| !is_empty(word)).collect();
    match left.is_empty() {
        true => None,
        false if left.len() == words.len() => Some(word.to_owned()),
        false => Some(left.join("_")),
    }
}
