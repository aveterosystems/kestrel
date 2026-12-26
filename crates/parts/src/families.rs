//! What sort of part one is by its reference alone, for lists of the parts of a design: the few that matter most go
//! first, and the many small ones together.

/// In the order of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Chips,
    Connectors,
    Switches,
    Crystals,
    Transistors,
    Diodes,
    Inductors,
    Jumpers,
    Fuses,
    Resistors,
    Capacitors,
    TestPoints,
    Holes,
    Other,
}

/// The letters parts are numbered with: the class letters of IEEE 315-1975, clause 22, what KiCad's own libraries use,
/// and what else is common. `T` is not in it, as it is a transformer to some and a transistor to others.
const LETTERS: &[(&str, Family)] = &[
    ("U", Family::Chips),
    ("IC", Family::Chips),
    ("A", Family::Chips),
    ("M", Family::Chips),
    ("MOD", Family::Chips),
    ("PS", Family::Chips),
    ("VR", Family::Chips),
    ("J", Family::Connectors),
    ("P", Family::Connectors),
    ("CN", Family::Connectors),
    ("CON", Family::Connectors),
    ("X", Family::Crystals),
    ("Y", Family::Crystals),
    ("SW", Family::Switches),
    ("S", Family::Switches),
    ("K", Family::Switches),
    ("RL", Family::Switches),
    ("Q", Family::Transistors),
    ("D", Family::Diodes),
    ("LED", Family::Diodes),
    ("L", Family::Inductors),
    ("FB", Family::Inductors),
    ("FL", Family::Inductors),
    ("JP", Family::Jumpers),
    ("SJ", Family::Jumpers),
    ("NT", Family::Jumpers),
    ("F", Family::Fuses),
    ("R", Family::Resistors),
    ("RN", Family::Resistors),
    ("RV", Family::Resistors),
    ("TH", Family::Resistors),
    ("C", Family::Capacitors),
    ("CP", Family::Capacitors),
    ("TP", Family::TestPoints),
    ("H", Family::Holes),
    ("MH", Family::Holes),
];

impl Family {
    /// The family of the part with a reference.
    pub fn of(reference: &str) -> Self {
        let end = reference.find(|c: char| !c.is_ascii_alphabetic());
        let letters = &reference[..end.unwrap_or(reference.len())];
        let known = LETTERS.iter().find(|(known, _)| *known == letters);
        known.map_or(Self::Other, |(_, family)| *family)
    }

    /// What the user reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Chips => "ICs and modules",
            Self::Connectors => "Connectors",
            Self::Switches => "Switches and relays",
            Self::Crystals => "Crystals",
            Self::Transistors => "Transistors",
            Self::Diodes => "Diodes and LEDs",
            Self::Inductors => "Inductors",
            Self::Jumpers => "Jumpers",
            Self::Fuses => "Fuses",
            Self::Resistors => "Resistors",
            Self::Capacitors => "Capacitors",
            Self::TestPoints => "Test points",
            Self::Holes => "Mounting holes",
            Self::Other => "Other",
        }
    }

    /// Whether a design has so many of them that a list is easier to read with them put away.
    pub fn is_small(self) -> bool {
        self >= Self::Transistors
    }
}

#[cfg(test)]
mod tests {
    use super::Family;

    #[test]
    fn references_say_what_goes_first() {
        // As a Feather board has them, with a stray question mark and a unit.
        let mut parts = [
            "C11", "R4", "JP1", "L1", "D3", "U2", "J4", "TP9", "H2", "LOGO1", "SW1", "Y2",
        ];
        parts.sort_by_key(|reference| Family::of(reference));
        assert_eq!(
            parts,
            [
                "U2", "J4", "SW1", "Y2", "D3", "L1", "JP1", "R4", "C11", "TP9", "H2", "LOGO1"
            ]
        );
        assert_eq!(Family::of("U?"), Family::Chips);
        assert_eq!(Family::of("U7B"), Family::Chips);
        assert_eq!(Family::of(""), Family::Other);
        assert!(Family::of("C1").is_small() && !Family::of("J1").is_small());
    }
}
