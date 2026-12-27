//! The keys people know from other programs.

use serde::{Deserialize, Serialize};

/// The program whose shortcuts are used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum KeySet {
    #[default]
    Altium,
    Orcad,
    Kicad,
}

impl KeySet {
    pub(crate) const ALL: [Self; 3] = [Self::Altium, Self::Orcad, Self::Kicad];

    pub(crate) fn title(self) -> &'static str {
        ["Altium Designer", "OrCAD", "KiCad"][self as usize]
    }

    /// The commands whose keys differ from Altium's.
    pub(super) fn changes(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Altium => &[],
            // From the OrCAD Capture quick reference for the schematic, and Allegro's function
            // keys for the board.
            Self::Orcad => &[
                ("route", "F3"),
                ("fit", "F2"),
                ("props", "F4|Ctrl+E"),
                ("measure", "Shift+F4"),
                ("bare", ""),
                ("symbol", "P"),
                ("wire", "W"),
                ("bus", "B"),
                ("label", "N"),
                ("power", "F|G"),
                ("nc", "X"),
                ("mirror", "H"),
                ("mirrorup", "V"),
                ("rotate", "R|Ctrl+R"),
                ("findboard", "Ctrl+F"),
                ("flip", "V B"),
            ],
            // From the KiCad 10 manuals.
            Self::Kicad => &[
                ("route", "X"),
                ("turn", "/"),
                ("corners", "Ctrl+/"),
                ("vianext", "V"),
                ("viakind", "Alt+Shift+V"),
                ("width", "W"),
                ("finish", "F"),
                ("drag", "D"),
                ("pair", "6"),
                ("tune", "7"),
                ("via", "V|Ctrl+Shift+X"),
                ("part", "A"),
                ("zone", "Ctrl+Shift+Z"),
                ("rulearea", "Ctrl+Shift+K"),
                ("side", "F"),
                ("lock", "L"),
                ("refill", "B"),
                ("refillchosen", ""),
                ("copper", "U"),
                ("others", "H"),
                ("symbol", "A"),
                ("wire", "W"),
                ("bus", "B"),
                ("label", "L"),
                ("power", "P"),
                ("sheet", "S"),
                ("nc", "Q"),
                ("sheetshape", "I"),
                ("move", "M"),
                ("placeparts", "Ctrl+M"),
                ("gather", "P"),
                ("duplicate", "Ctrl+D"),
                ("rotate", "R"),
                ("rotateback", "Shift+R"),
                ("props", "E"),
                ("measure", "Ctrl+Shift+M"),
                ("units", "Ctrl+U"),
                ("gridfiner", "N"),
                ("gridcoarser", "Shift+N"),
                ("d3", "Alt+3|3"),
                ("sidebottom", ""),
                ("fit", "Home|Ctrl+Home"),
                ("centre", ""),
                ("replace", "Ctrl+Alt+F"),
                ("breakwire", ""),
                ("update", "F8"),
                ("nextfound", "F9"),
                ("prevfound", "Shift+F9"),
                ("findboard", "Ctrl+F"),
                ("redo", "Ctrl+Y"),
                ("flip", ""),
                ("viewopts", ""),
            ],
        }
    }
}
