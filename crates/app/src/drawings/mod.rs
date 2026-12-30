//! The drawing areas: the board, the schematic and the board in 3D, and what they share.
//!
//! - `panes`: which drawing fills which area
//! - `bar`: the bar along the top of each drawing, with its name and its own buttons
//! - `strips`: the strip under each drawing, with a tab for each layer or sheet
//! - `eye`: the camera of a flat drawing and how it moves
//! - `film`: showing a design being made, step by step
//! - `movement`: moving a drawing with the wheel, a pinch, a drag or the keys
//! - `pointer`: following the pointer over a drawing, clicks and boxes
//! - `shows`: what the user asked the drawings to show
//! - `net_colours`: the colours of nets, and what takes them
//! - `seeing`: seeing one thing among many: through a layer, a lit net beside the rest, and the style of net colours
//! - `small_footprint`: small pictures of footprints in panels and lists
//! - `small_symbol`: the same of a symbol, as it stands on its sheet
//! - `card`: getting a scene onto the graphics card
//! - `board`, `schematic`, `board_3d`: the three drawings

mod bar;
pub(crate) mod board;
pub(crate) mod board_3d;
pub(crate) mod card;
pub(crate) mod eye;
pub(crate) mod film;
mod movement;
pub(crate) mod net_colours;
mod panes;
pub(crate) mod pointer;
pub(crate) mod schematic;
pub(crate) mod seeing;
pub(crate) mod shows;
pub(crate) mod small_footprint;
mod small_symbol;
mod strips;

use gpui::App;

pub(crate) use movement::pixels;
pub(crate) use strips::SoloLayer;

use crate::{
    drawings::eye::Eye,
    workspace::{View, Workspace},
};

/// Which of the drawings something is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawingId {
    Sheet,
    Board,
    /// The board in 3D.
    Solid,
}

/// Something the pointer can be over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    Board(ecad_render::Item),
    Sheet(ecad_nets::Item),
}

impl Workspace {
    /// The area of the window a drawing is in.
    pub(crate) fn pane_of(&self, drawing: DrawingId) -> usize {
        match drawing {
            DrawingId::Sheet => 0,
            DrawingId::Board => 1,
            DrawingId::Solid => self.board_3d.pane,
        }
    }

    /// Which drawing an area of the window shows.
    pub(crate) fn drawing_in_pane(&self, i: usize) -> DrawingId {
        match i {
            _ if self.board_3d.shown && self.board_3d.pane == i => DrawingId::Solid,
            0 => DrawingId::Sheet,
            _ => DrawingId::Board,
        }
    }

    /// The drawing that commands go to.
    pub(crate) fn active_drawing(&self) -> DrawingId {
        let twin = self.view == View::Split && self.settings.layout.twin;
        self.drawing_in_pane(usize::from(!self.sheet_active() && !(twin && self.on_sheet)))
    }

    /// `None` for the board in 3D, which is looked at in another way.
    pub(crate) fn eye_of<'a>(&self, drawing: DrawingId, cx: &'a App) -> Option<&'a Eye> {
        match drawing {
            DrawingId::Sheet => Some(&self.sheet_canvas.read(cx).drawer().eye),
            DrawingId::Board if self.in_footprint() => self.footprint.open.as_deref().map(|e| e.canvas_eye(cx)),
            DrawingId::Board if self.in_symbol() => self.symbol.open.as_deref().map(|e| e.canvas_eye(cx)),
            DrawingId::Board => Some(&self.board_canvas.read(cx).drawer().eye),
            DrawingId::Solid => None,
        }
    }
}
