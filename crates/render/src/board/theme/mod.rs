//! The colours of a board.
//!
//! - `mod`: every colour in the picture, and which letters can be read on one
//! - `ready`: the ready-made colours to start from

mod ready;
#[cfg(test)]
mod tests;

use ecad_model::*;

use crate::{
    board::layers::is_copper,
    colour::{Colour, contrast},
    flat::palette::Palette,
};

pub use ready::{Ready, copper_colour};

/// Every colour in the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub ground: Colour,
    pub board: Colour,
    pub grid: Colour,
    /// Of all layers but the active one, when they show in one tone.
    pub tone: Colour,
    /// The board's edge, connections still to route, part names.
    pub ink: Colour,
    pub faint: Colour,
    /// Rings of pads that go through the board.
    pub ring: Colour,
    /// Rings of vias. Without a colour they have that of the copper layer in front, or of `ring` if none is.
    pub via: Option<Colour>,
    /// A line just inside the edge of vias, for those with the colour of the copper around them.
    pub via_rim: Colour,
    pub hole: Colour,
    /// Holes of vias, which can so be told from those that parts go into.
    pub via_hole: Colour,
    /// Lit pads and whatever is selected.
    pub gold: Colour,
    pub error: Colour,
    pub warning: Colour,
    /// What was added since an earlier version. What was removed takes `error`, and what changed `warning`.
    pub added: Colour,
    /// The box that selects.
    pub action: Colour,
    /// Around lit tracks.
    pub glow: Colour,
    /// Dark and light letters. On each colour of copper goes the one that reads better.
    pub letters: [Colour; 2],
    /// One for each of the board's layers. Missing ones take `faint`.
    pub layers: Vec<Colour>,
}

impl Theme {
    /// Flat copper on charcoal.
    pub fn dark(board: &Board) -> Self {
        Self::ready(Ready::Standard, true, board)
    }

    /// Deep colours on a white ground.
    pub fn light(board: &Board) -> Self {
        Self::ready(Ready::Standard, false, board)
    }

    /// The colour of vias while a layer is in front.
    pub fn via_on(&self, active: LayerId, board: &Board) -> Colour {
        let in_front = || self.layers.get(active.0 as usize).filter(|_| is_copper(board, active));
        self.via.or_else(|| in_front().copied()).unwrap_or(self.ring)
    }

    /// What lies round letters in `ink`, so that they can be read on anything.
    pub(crate) fn halo(&self) -> Colour {
        [self.ground, self.board, self.letters[0]]
            .into_iter()
            .find(|colour| contrast(*colour, self.ink) >= 4.5)
            .unwrap_or(self.letters[1])
    }

    /// Whether what is printed can be read, both on the copper of its side and on the bare board.
    pub(crate) fn can_read_print(&self, print: LayerId, board: &Board) -> bool {
        let colour = |l: LayerId| self.layers.get(l.0 as usize).copied();
        let side = board.layers.get(print.0 as usize).map(|l| l.side);
        let copper = board
            .copper()
            .find(|l| board.layers.get(l.0 as usize).map(|l| l.side) == side);
        let Some(ink) = colour(print) else { return false };
        let under = [Some(self.board), copper.and_then(colour)];
        under.into_iter().flatten().all(|under| contrast(ink, under) > 1.5)
    }

    /// Whether these letters can be read on a colour. Those in `ink` bring what they lie on with them.
    pub(crate) fn reads(&self, letters: Palette, on: Colour) -> bool {
        let colour = match letters {
            Palette::DarkLetters => self.letters[0],
            Palette::LightLetters => self.letters[1],
            _ => return true,
        };
        contrast(colour, on) > 3.0
    }

    /// Letters that can be read on a colour. Dark ones have to be clearly better, as they look duller than they
    /// measure on strong red and blue.
    pub(crate) fn letters_on(&self, copper: Colour) -> Palette {
        let [dark, light] = self.letters.map(|letters| contrast(letters, copper));
        if dark > light * 1.3 {
            Palette::DarkLetters
        } else {
            Palette::LightLetters
        }
    }
}
