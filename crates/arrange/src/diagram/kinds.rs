//! What a block is for, and the colours that say so on the diagram and in the list of the cover.

use ecad_edit::schematic::Setting;
use ecad_model::{ChildSheet, LineStyle, SchFill};

/// What a block of a design is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Power,
    Control,
    Memory,
    Interface,
    /// Sensors and analogue circuits.
    Analogue,
    Radio,
    /// Motors, lamps, valves and what switches them.
    Drive,
    Other,
}

/// The colours of a box, as red, green, blue and strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Colours {
    pub inside: Option<[u8; 4]>,
    pub edge: Option<[u8; 4]>,
}

impl BlockKind {
    /// Each with the word for it.
    pub const ALL: [(&str, Self); 8] = [
        ("power", Self::Power),
        ("control", Self::Control),
        ("memory", Self::Memory),
        ("interface", Self::Interface),
        ("analogue", Self::Analogue),
        ("radio", Self::Radio),
        ("drive", Self::Drive),
        ("other", Self::Other),
    ];

    /// The inside is pale enough to write on, and the edge is strong enough to be told apart on its own.
    pub(super) fn colours(self) -> Colours {
        let (inside, edge) = match self {
            Self::Power => (0xfbdad5, 0xc0392b),
            Self::Control => (0xd6e4fa, 0x2f6fc4),
            Self::Memory => (0xe6d9f6, 0x7d4bb5),
            Self::Interface => (0xd0eeec, 0x1c8a8a),
            Self::Analogue => (0xdaf0d3, 0x3f8f3a),
            Self::Radio => (0xf9d9ea, 0xc2408a),
            Self::Drive => (0xfde4c0, 0xc77a14),
            Self::Other => (0xe6e9ed, 0x6b7480),
        };
        Colours {
            inside: Some(opaque(inside)),
            edge: Some(opaque(edge)),
        }
    }
}

impl Colours {
    /// Those that a box has now.
    pub fn of(child: &ChildSheet) -> Self {
        Self {
            inside: child.fill,
            edge: child.border,
        }
    }

    /// The settings that give a box these colours.
    pub fn settings(self) -> [Setting; 2] {
        [
            Setting::Fill(self.inside.map_or(SchFill::Background, SchFill::Colour)),
            Setting::Line {
                width: 0,
                style: LineStyle::Solid,
                colour: self.edge,
            },
        ]
    }
}

/// A colour written as `0xRRGGBB`.
pub(super) fn opaque(colour: u32) -> [u8; 4] {
    let [_, r, g, b] = colour.to_be_bytes();
    [r, g, b, 255]
}
