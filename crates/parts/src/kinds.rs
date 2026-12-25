//! Sorting parts into a few kinds, by the library they are in and the letters they are numbered with.

use crate::{SymbolEntry, SymbolLibrary};

/// What sort of part it is. In the order of the alphabet, with the two that are hardly parts at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Amplifiers,
    Capacitors,
    Connectors,
    Crystals,
    Diodes,
    Displays,
    Inductors,
    Interface,
    Memory,
    Power,
    Processors,
    Resistors,
    Sensors,
    Switches,
    Transistors,
    Other,
    PowerSymbols,
}

impl Kind {
    pub const ALL: [Self; 17] = [
        Self::Amplifiers,
        Self::Capacitors,
        Self::Connectors,
        Self::Crystals,
        Self::Diodes,
        Self::Displays,
        Self::Inductors,
        Self::Interface,
        Self::Memory,
        Self::Power,
        Self::Processors,
        Self::Resistors,
        Self::Sensors,
        Self::Switches,
        Self::Transistors,
        Self::Other,
        Self::PowerSymbols,
    ];

    /// What the user reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Amplifiers => "Amplifiers",
            Self::Capacitors => "Capacitors",
            Self::Connectors => "Connectors",
            Self::Crystals => "Crystals and timing",
            Self::Diodes => "Diodes and LEDs",
            Self::Displays => "Displays",
            Self::Inductors => "Inductors",
            Self::Interface => "Interface and logic",
            Self::Memory => "Memory",
            Self::Power => "Power",
            Self::Processors => "Processors and radio",
            Self::Resistors => "Resistors and passives",
            Self::Sensors => "Sensors",
            Self::Switches => "Switches and relays",
            Self::Transistors => "Transistors",
            Self::Other => "Other",
            Self::PowerSymbols => "Power symbols",
        }
    }
}

/// How the names of libraries begin. The first that fits counts.
const LIBRARIES: &[(&str, Kind)] = &[
    ("Amplifier", Kind::Amplifiers),
    ("Comparator", Kind::Amplifiers),
    ("RF_Amplifier", Kind::Amplifiers),
    ("Connector", Kind::Connectors),
    ("Crystal", Kind::Crystals),
    ("Oscillator", Kind::Crystals),
    ("Timer", Kind::Crystals),
    ("Diode", Kind::Diodes),
    ("LED", Kind::Diodes),
    ("Display", Kind::Displays),
    ("Driver_Display", Kind::Displays),
    ("Transformer", Kind::Inductors),
    ("Memory", Kind::Memory),
    ("Battery", Kind::Power),
    ("Converter_", Kind::Power),
    ("Power_", Kind::Power),
    ("Reference_", Kind::Power),
    ("Regulator", Kind::Power),
    ("CPU", Kind::Processors),
    ("DSP_", Kind::Processors),
    ("GPU", Kind::Processors),
    ("MCU", Kind::Processors),
    ("CPLD", Kind::Processors),
    ("FPGA", Kind::Processors),
    ("RF", Kind::Processors),
    ("Potentiometer_Digital", Kind::Resistors),
    ("Sensor", Kind::Sensors),
    ("Relay", Kind::Switches),
    ("Switch", Kind::Switches),
    ("Jumper", Kind::Switches),
    ("Analog_Switch", Kind::Switches),
    ("Transistor", Kind::Transistors),
    ("Triac", Kind::Transistors),
    ("4xxx", Kind::Interface),
    ("74x", Kind::Interface),
    ("Analog", Kind::Interface),
    ("Audio", Kind::Interface),
    ("Buffer", Kind::Interface),
    ("Driver", Kind::Interface),
    ("Interface", Kind::Interface),
    ("Isolator", Kind::Interface),
    ("Logic", Kind::Interface),
    ("Video", Kind::Interface),
    ("Mechanical", Kind::Other),
    ("Graphic", Kind::Other),
    ("Simulation", Kind::Other),
];

/// What the letters of a part say, for libraries that hold parts of many kinds.
const LETTERS: &[(&str, Kind)] = &[
    ("C", Kind::Capacitors),
    ("CN", Kind::Connectors),
    ("J", Kind::Connectors),
    ("P", Kind::Connectors),
    ("X", Kind::Crystals),
    ("Y", Kind::Crystals),
    ("D", Kind::Diodes),
    ("LED", Kind::Diodes),
    ("DS", Kind::Displays),
    ("FB", Kind::Inductors),
    ("FL", Kind::Inductors),
    ("L", Kind::Inductors),
    ("T", Kind::Inductors),
    ("BT", Kind::Power),
    ("F", Kind::Power),
    ("PS", Kind::Power),
    ("SC", Kind::Power),
    ("R", Kind::Resistors),
    ("RN", Kind::Resistors),
    ("RV", Kind::Resistors),
    ("TH", Kind::Resistors),
    ("K", Kind::Switches),
    ("SW", Kind::Switches),
    ("JP", Kind::Switches),
    ("Q", Kind::Transistors),
];

/// The kind of a symbol.
pub fn kind_of(library: &SymbolLibrary, symbol: &SymbolEntry) -> Kind {
    if symbol.is_power {
        return Kind::PowerSymbols;
    }
    let by_library = LIBRARIES.iter().find(|(start, _)| library.name.starts_with(start));
    let by_letters = || LETTERS.iter().find(|(letters, _)| *letters == &*symbol.reference);
    by_library.or_else(by_letters).map_or(Kind::Other, |(_, kind)| *kind)
}
