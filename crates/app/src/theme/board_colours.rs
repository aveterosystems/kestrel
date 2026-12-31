//! The colours of a board besides those of its copper layers, which the user can change as well.

use ecad_model::{Board, LayerId, LayerKind};
use ecad_render::{Colour, Ready, Theme, rgb};
use serde::{Deserialize, Serialize};

use super::Mode;

/// Something on the board with a colour of its own. Top and bottom have the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoardColour {
    Silkscreen,
    Courtyards,
    Outlines,
    Mask,
    Paste,
    Edge,
    Pads,
    Vias,
    ViaHoles,
    Board,
    Background,
}

impl BoardColour {
    pub(crate) const ALL: [(Self, &str); 11] = [
        (Self::Silkscreen, "Silkscreen"),
        (Self::Courtyards, "Courtyards"),
        (Self::Outlines, "Outlines"),
        (Self::Mask, "Mask"),
        (Self::Paste, "Paste"),
        (Self::Edge, "Board edge"),
        (Self::Pads, "Plated pads"),
        (Self::Vias, "Vias"),
        (Self::ViaHoles, "Via holes"),
        (Self::Board, "Board"),
        (Self::Background, "Background"),
    ];

    pub(crate) fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(what, _)| *what == self)
            .map_or("", |(_, name)| name)
    }

    /// The layers that have it.
    fn kind(self) -> Option<LayerKind> {
        Some(match self {
            Self::Silkscreen => LayerKind::Silk,
            Self::Courtyards => LayerKind::Courtyard,
            Self::Outlines => LayerKind::Fab,
            Self::Mask => LayerKind::Mask,
            Self::Paste => LayerKind::Paste,
            Self::Edge => LayerKind::Edge,
            _ => return None,
        })
    }

    /// What it is in a drawing with a layer in front. `None` for layers that the board does not have.
    pub(crate) fn of(self, theme: &Theme, board: &Board, active: LayerId) -> Option<Colour> {
        Some(match self {
            Self::Pads => theme.ring,
            Self::Vias => theme.via_on(active, board),
            Self::ViaHoles => theme.via_hole,
            Self::Board => theme.board,
            Self::Background => theme.ground,
            _ => {
                let mut layers = board.layers.iter().zip(&theme.layers);
                *layers.find(|(layer, _)| Some(layer.kind) == self.kind())?.1
            }
        })
    }

    /// Gives a drawing this colour. What is see-through stays so.
    pub(crate) fn give(self, theme: &mut Theme, board: &Board, colour: u32) {
        let colour = rgb(colour);
        match self {
            Self::Pads => theme.ring = colour,
            Self::Vias => theme.via = Some(colour),
            Self::ViaHoles => theme.via_hole = colour,
            Self::Board => theme.board = colour,
            Self::Background => theme.ground = colour,
            _ => {
                let layers = board.layers.iter().zip(&mut theme.layers);
                for (_, own) in layers.filter(|(layer, _)| Some(layer.kind) == self.kind()) {
                    own[..3].copy_from_slice(&colour[..3]);
                }
            }
        }
    }
}

/// The ready-made colours that a dark or a light window has.
pub(crate) fn ready_made(mode: Mode) -> &'static [(&'static str, Ready)] {
    const ALL: [(&str, Ready); 3] = [
        ("Standard", Ready::Standard),
        ("Calm", Ready::Calm),
        ("Dark board", Ready::DarkBoard),
    ];
    match mode {
        // Its board is dark as it is.
        Mode::Dark => &ALL[..2],
        Mode::Light => &ALL,
    }
}
