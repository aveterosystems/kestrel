//! What a connector is there for, as far as its pins say.
//!
//! One for a programmer needs no capacitor: that between VDD and GND is at the pins of the microcontroller, and is there
//! whether the connector is fitted or not (Microchip, tinyAVR 2 Family data sheet, 4.4).

use ecad_model::NetId;

use super::Finder;
use crate::circuit::{Sort, is_called};

/// Names of pins and nets that a chip is programmed and debugged by.
const PROGRAMMING: &[&str] = &[
    "UPDI",
    "PDI",
    "DEBUGWIRE",
    "SWDIO",
    "SWCLK",
    "SWDCLK",
    "SWO",
    "SWV",
    "TCK",
    "TMS",
    "TDI",
    "TDO",
    "TRST",
    "NTRST",
    "JTCK",
    "JTMS",
    "JTDI",
    "JTDO",
    "NJTRST",
    "PGC",
    "PGD",
    "ICSPCLK",
    "ICSPDAT",
    "RESET",
    "RST",
    "NRST",
    "MCLR",
    "RESETN",
    "NRESET",
    "RSTN",
    "SRST",
    "NSRST",
];

/// Lines that stand beside those on such a connector, and mean nothing by themselves.
const BESIDE: &[&str] = &["MISO", "MOSI", "SCK", "TX", "RX", "TXD", "RXD", "BOOT"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    /// It brings a supply in or passes one on, and nothing else.
    Power,
    /// It programs a chip, which gives it its supply.
    Programming,
    Signals,
}

impl Finder<'_> {
    /// Anything that is no connector counts as one for signals.
    pub(super) fn use_of(&self, part: usize) -> Use {
        let circuit = self.circuit;
        if circuit.sort(part) != Sort::Connector {
            return Use::Signals;
        }
        let pins = &circuit.part(part).pins;
        let is_line = |net| !self.supply_nets.contains(&net) && !circuit.is_ground(net) && circuit.on(net).count() > 1;
        let lines = pins.iter().map(|pin| pin.net).filter(|net| is_line(*net));
        let says = |net, words| {
            let mut chips = circuit.of_sort(net, Sort::Chip);
            is_called(&circuit.net(net).short.to_uppercase(), words) || chips.any(|at| circuit.pin(at).says(words))
        };
        let lines: Vec<NetId> = lines.collect();
        let programs = lines.iter().any(|net| says(*net, PROGRAMMING));
        let is_all = lines.iter().all(|net| says(*net, PROGRAMMING) || says(*net, BESIDE));
        match lines.is_empty() {
            true => Use::Power,
            false if programs && is_all => Use::Programming,
            false => Use::Signals,
        }
    }
}
