//! The board in 3D.
//!
//! - `eye`: the camera and how it moves
//! - `draw`: drawing the board and its parts on the graphics card
//! - `follow`: keeping up with edits
//! - `pointer`: what is under the pointer, which turning and zooming hold on to
//! - `picture`: saving the view as a picture
//! - `view`: keeping it up to date with the design and what is selected
//! - `controls`: the cutting slider and the names of layers that float over it
//! - `names`: the names of parts that float over them
//! - `cube`: the cube in the corner that shows and changes the direction
//! - `alone`: a part by itself, for the part browser; `portrait`: a board by itself, for the opening screen

mod alone;
mod controls;
mod cube;
mod draw;
mod eye;
mod follow;
mod names;
mod picture;
mod pointer;
pub(crate) mod portrait;
#[cfg(test)]
mod tests;
mod view;

use ecad_canvas::Canvas;
use ecad_render::three::Cut;
use gpui::{Context, Entity};

use crate::{design::Design, drawings::board::SharedBoardOnCard, workspace::Workspace};

pub(crate) use draw::{Board3dDraw, ModelShown, canvas_of};

/// The board in 3D, which shows in one pane at a time.
pub(crate) struct Board3d {
    pub canvas: Entity<Canvas<Board3dDraw>>,
    /// The pane it is in, or was in last.
    pub pane: usize,
    pub shown: bool,
    pub options: Options3d,
}

impl Board3d {
    pub(crate) fn new(design: &Design, on_card: SharedBoardOnCard, cx: &mut Context<Workspace>) -> Self {
        Self {
            canvas: canvas_of(design, on_card, cx),
            pane: 1,
            shown: false,
            options: Options3d::default(),
        }
    }
}

/// What the user chose for the board in 3D.
#[derive(Clone)]
pub(crate) struct Options3d {
    /// How far the layers are apart and how much is cut away, from 0 to 1.
    pub spread: f32,
    pub cut: f32,
    /// The cut runs along the board and not across it.
    pub along: bool,
    /// Where the cut is, worked out when the slider moves so that turning the board leaves it there.
    at: Option<Cut>,
    pub flat: bool,
    pub parts: bool,
    /// Parts that are not placed show see-through.
    pub not_placed: bool,
    pub mask: bool,
    pub board: bool,
    /// In place of the colour from the board's stack.
    pub colour: Option<usize>,
}

impl Default for Options3d {
    fn default() -> Self {
        Self {
            spread: 0.,
            cut: 0.,
            along: false,
            at: None,
            flat: false,
            parts: true,
            not_placed: false,
            mask: true,
            board: true,
            colour: None,
        }
    }
}

/// Colours a solder mask comes in.
pub(crate) const MASKS: [(&str, u32); 6] = [
    ("Green", 0x0b5a33),
    ("Blue", 0x12386f),
    ("Black", 0x15171a),
    ("Red", 0x741a1a),
    ("Purple", 0x3b1a5e),
    ("White", 0xdfe3e2),
];
